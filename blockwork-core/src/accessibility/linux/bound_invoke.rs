use super::*;
use tokio::time::timeout_at;

#[derive(Debug, Serialize, serde::Deserialize)]
#[serde(tag = "reason", content = "detail", rename_all = "snake_case")]
pub enum Refusal {
    Absent,
    Ambiguous,
    Unavailable(String),
    Invalidated(String),
    Expired,
    Cancelled,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Absent => f.write_str("No visible AT-SPI frame and button matched"),
            Self::Ambiguous => f.write_str("More than one AT-SPI frame or button matched"),
            Self::Unavailable(detail) | Self::Invalidated(detail) => f.write_str(detail),
            Self::Expired => f.write_str("The button binding expired"),
            Self::Cancelled => f.write_str("The run was stopped"),
        }
    }
}

#[derive(Debug, Serialize, serde::Deserialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum Dispatch {
    NotSent(Refusal),
    ProtocolReply(bool),
    ReplyUnknown(String),
}

#[derive(Debug, Serialize)]
pub struct TargetIdentity<'a> {
    pub bus_name: &'a str,
    pub frame_path: &'a str,
    pub element_path: &'a str,
}

/// Single-use AT-SPI reference. Holds its own connection and never reconnects.
pub struct BoundInvoke {
    bus: AccessibilityConnection,
    app: ObjectRefOwned,
    ancestry: Vec<ObjectRefOwned>,
    primary_action: String,
    expires_at: Instant,
}

impl BoundInvoke {
    /// Select one visible AT-SPI window by exact app and window name, then one
    /// visible element within it by exact name and role.
    pub fn bind(
        app_name: &str,
        frame_name: &str,
        element_name: &str,
        role: Role,
        expires_at: Instant,
    ) -> Result<Self, Refusal> {
        enabled().map_err(Refusal::Unavailable)?;
        if Instant::now() >= expires_at {
            return Err(Refusal::Expired);
        }
        let _runtime = crate::dbus::enter();
        futures_lite::future::block_on(async {
            timeout_at(expires_at.into(), async {
                let bus = connect().await.map_err(Refusal::Unavailable)?;
                let (app, frame) = select_frame(&bus, app_name, frame_name).await?;
                let ancestry = select_element(bus.connection(), frame, element_name, role).await?;
                let mut bound = Self {
                    bus,
                    app,
                    ancestry,
                    primary_action: String::new(),
                    expires_at,
                };
                bound.primary_action = bound.validate().await.map_err(Refusal::Invalidated)?;
                if Instant::now() >= expires_at {
                    return Err(Refusal::Expired);
                }
                Ok(bound)
            })
            .await
            .map_err(|_| Refusal::Expired)?
        })
    }

    pub fn identity(&self) -> TargetIdentity<'_> {
        TargetIdentity {
            bus_name: self.app.name_as_str().expect("unique provider name"),
            frame_path: self.ancestry[0].path_as_str(),
            element_path: self.element().path_as_str(),
        }
    }

    /// A protocol reply says nothing about toolkit acceptance or output.
    pub fn invoke(self, cancelled: impl Fn() -> bool) -> Dispatch {
        if let Err(error) = enabled() {
            return Dispatch::NotSent(Refusal::Unavailable(error));
        }
        let _runtime = crate::dbus::enter();
        futures_lite::future::block_on(async {
            if cancelled() {
                return Dispatch::NotSent(Refusal::Cancelled);
            }
            if Instant::now() >= self.expires_at {
                return Dispatch::NotSent(Refusal::Expired);
            }
            let deadline = self.expires_at.into();
            let action = match timeout_at(deadline, async {
                if self.validate().await? != self.primary_action {
                    return Err("The bound element's primary action changed".into());
                }
                Ok(proxy!(ActionProxy, self.bus.connection(), self.element()))
            })
            .await
            {
                Ok(Ok(action)) => action,
                Ok(Err(error)) => return Dispatch::NotSent(Refusal::Invalidated(error)),
                Err(_) => return Dispatch::NotSent(Refusal::Expired),
            };
            if cancelled() {
                return Dispatch::NotSent(Refusal::Cancelled);
            }
            if Instant::now() >= self.expires_at {
                return Dispatch::NotSent(Refusal::Expired);
            }
            match timeout_at(deadline, action.do_action(0)).await {
                Ok(Ok(reply)) => Dispatch::ProtocolReply(reply),
                Ok(Err(error)) => Dispatch::ReplyUnknown(error.to_string()),
                Err(_) => Dispatch::ReplyUnknown("AT-SPI reply deadline elapsed".into()),
            }
        })
    }

    fn element(&self) -> &ObjectRefOwned {
        self.ancestry.last().expect("bound element")
    }

    async fn validate(&self) -> Result<String, String> {
        let conn = self.bus.connection();
        let root = self
            .bus
            .root_accessible_on_registry()
            .await
            .map_err(|e| e.to_string())?;
        let registered = root.get_children().await.map_err(|e| e.to_string())?;
        if !registered.contains(&self.app) {
            return Err("The bound AT-SPI provider left the registry".into());
        }
        let mut parent = &self.app;
        for (index, object) in self.ancestry.iter().enumerate() {
            let proxy = accessible(conn, object).await?;
            let state = proxy.get_state().await.map_err(|e| e.to_string())?;
            if !live(&state) {
                return Err(format!(
                    "The bound accessible object is no longer live: {}",
                    object.path_as_str()
                ));
            }
            let endpoint = index == 0 || index == self.ancestry.len() - 1;
            if endpoint && (!visible(&state) || !enabled_in(&state)) {
                return Err(format!(
                    "The bound accessible object is hidden or disabled: {}",
                    object.path_as_str()
                ));
            }
            if proxy.parent().await.map_err(|e| e.to_string())? != *parent
                || !accessible(conn, parent)
                    .await?
                    .get_children()
                    .await
                    .map_err(|e| e.to_string())?
                    .contains(object)
            {
                return Err("The bound element's accessible ancestry changed".into());
            }
            parent = object;
        }

        let action = proxy!(ActionProxy, conn, self.element());
        let name = action.get_name(0).await.map_err(|e| e.to_string())?;
        if name.is_empty() {
            return Err("The bound element exposes no primary action".into());
        }
        Ok(name)
    }
}

async fn select_frame(
    bus: &AccessibilityConnection,
    app_name: &str,
    frame_name: &str,
) -> Result<(ObjectRefOwned, ObjectRefOwned), Refusal> {
    let conn = bus.connection();
    let root = bus
        .root_accessible_on_registry()
        .await
        .map_err(unavailable)?;
    let mut selected = None;
    for app in root.get_children().await.map_err(unavailable)? {
        let proxy = accessible(conn, &app).await.map_err(Refusal::Unavailable)?;
        if proxy.name().await.map_err(unavailable)? != app_name {
            continue;
        }
        require_provider(&app)?;
        for frame in proxy.get_children().await.map_err(unavailable)? {
            let window = accessible(conn, &frame)
                .await
                .map_err(Refusal::Unavailable)?;
            if is_window(window.get_role().await.map_err(unavailable)?)
                && window.name().await.map_err(unavailable)? == frame_name
                && visible(&window.get_state().await.map_err(unavailable)?)
            {
                require_same_provider(&app, &frame)?;
                if selected.is_some() {
                    return Err(Refusal::Ambiguous);
                }
                selected = Some((app.clone(), frame));
            }
        }
    }
    selected.ok_or(Refusal::Absent)
}

async fn select_element(
    conn: &Connection,
    frame: ObjectRefOwned,
    element_name: &str,
    role: Role,
) -> Result<Vec<ObjectRefOwned>, Refusal> {
    let mut seen = HashSet::new();
    let mut queue = VecDeque::from([vec![frame]]);
    let mut selected = None;
    while let Some(path) = queue.pop_front() {
        let object = path.last().expect("traversal starts at the frame");
        if !seen.insert(key(object)) {
            return Err(Refusal::Invalidated(
                "The accessible tree contains a repeated reference".into(),
            ));
        }
        if seen.len() > LIMIT_NODES || path.len() > LIMIT_DEPTH {
            return Err(Refusal::Unavailable(
                "The accessible tree exceeds the search limit".into(),
            ));
        }
        let proxy = accessible(conn, object)
            .await
            .map_err(Refusal::Unavailable)?;
        if path.len() > 1 {
            let found_role = proxy.get_role().await.map_err(unavailable)?;
            if is_window(found_role) || found_role == Role::PasswordText {
                continue;
            }
            if found_role == role
                && proxy.name().await.map_err(unavailable)? == element_name
                && visible(&proxy.get_state().await.map_err(unavailable)?)
            {
                if selected.is_some() {
                    return Err(Refusal::Ambiguous);
                }
                selected = Some(path.clone());
            }
        }
        let children = proxy.get_children().await.map_err(unavailable)?;
        if seen.len() + queue.len() + children.len() > LIMIT_NODES {
            return Err(Refusal::Unavailable(
                "The accessible tree exceeds the search limit".into(),
            ));
        }
        for child in children {
            require_same_provider(&path[0], &child)?;
            let mut path = path.clone();
            path.push(child);
            queue.push_back(path);
        }
    }
    selected.ok_or(Refusal::Absent)
}

fn require_provider(object: &ObjectRefOwned) -> Result<(), Refusal> {
    let provider = object.name_as_str().unwrap_or_default();
    zbus::names::UniqueName::try_from(provider)
        .map(|_| ())
        .map_err(|_| Refusal::Unavailable("AT-SPI did not expose a unique provider name".into()))
}

fn require_same_provider(parent: &ObjectRefOwned, child: &ObjectRefOwned) -> Result<(), Refusal> {
    if parent.name_as_str() == child.name_as_str() {
        Ok(())
    } else {
        Err(Refusal::Unavailable(
            "Cross-provider accessible ancestry is unsupported".into(),
        ))
    }
}

fn live(state: &atspi::StateSet) -> bool {
    !state.is_empty() && !state.contains(State::Defunct) && !state.contains(State::Stale)
}

fn visible(state: &atspi::StateSet) -> bool {
    live(state) && state.contains(State::Visible) && state.contains(State::Showing)
}

fn unavailable(error: impl std::fmt::Display) -> Refusal {
    Refusal::Unavailable(error.to_string())
}
