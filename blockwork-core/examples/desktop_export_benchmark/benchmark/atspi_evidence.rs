use super::Result;
use crate::workflow::EXPORT_TITLE;
use atspi::proxy::{accessible::AccessibleProxy, action::ActionProxy, component::ComponentProxy};
use atspi::{CoordType, ObjectRefOwned, Role, State};
use atspi_connection::AccessibilityConnection;
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;
use zbus::{Connection, proxy::CacheProperties};

#[derive(Serialize)]
pub(super) struct Sample {
    pub(super) frame: Identity,
    pub(super) button: Identity,
    pub(super) frame_active: bool,
    pub(super) frame_attributes: BTreeMap<String, String>,
    pub(super) frame_accessible_id: String,
    pub(super) frame_screen_extents: (i32, i32, i32, i32),
}

#[derive(PartialEq, Eq, Serialize)]
pub(super) struct Identity {
    pub(super) bus_name: String,
    pub(super) object_path: String,
}

impl Identity {
    fn new(object: &ObjectRefOwned) -> Result<Self> {
        let bus_name = object
            .name_as_str()
            .ok_or("AT-SPI reference has no bus name")?;
        let _ = zbus::names::UniqueName::try_from(bus_name)?;
        Ok(Self {
            bus_name: bus_name.into(),
            object_path: object.path_as_str().into(),
        })
    }

    async fn accessible<'a>(&'a self, conn: &'a Connection) -> Result<AccessibleProxy<'a>> {
        Ok(AccessibleProxy::builder(conn)
            .destination(self.bus_name.as_str())?
            .path(self.object_path.as_str())?
            .cache_properties(CacheProperties::No)
            .build()
            .await?)
    }
}

pub(super) struct Probe {
    runtime: tokio::runtime::Runtime,
    bus: AccessibilityConnection,
}

impl Probe {
    pub(super) fn new() -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let address = std::env::var("AT_SPI_BUS_ADDRESS")?.parse()?;
        let bus = runtime.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(1),
                AccessibilityConnection::from_address(address),
            )
            .await
        })??;
        Ok(Self { runtime, bus })
    }

    pub(super) fn sample(&self) -> Result<Sample> {
        self.runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(1), self.sample_tree()).await?
        })
    }

    async fn sample_tree(&self) -> Result<Sample> {
        let conn = self.bus.connection();
        let registry = self.bus.root_accessible_on_registry().await?;
        let mut frames = Vec::new();
        for app in registry.get_children().await? {
            let app = Identity::new(&app)?;
            let root = app.accessible(conn).await?;
            if root.name().await? != "blockwork-export-target" {
                continue;
            }
            for object in root.get_children().await? {
                let frame = Identity::new(&object)?;
                let window = frame.accessible(conn).await?;
                if window.name().await? == EXPORT_TITLE {
                    frames.push(frame);
                }
            }
        }
        let [frame] = <[_; 1]>::try_from(frames).map_err(|frames: Vec<_>| {
            format!("Expected one fixture export frame, saw {}", frames.len())
        })?;
        let window = frame.accessible(conn).await?;
        let mut queue = VecDeque::from(window.get_children().await?);
        let mut buttons = Vec::new();
        while let Some(object) = queue.pop_front() {
            let identity = Identity::new(&object)?;
            let proxy = identity.accessible(conn).await?;
            if proxy.get_role().await? == Role::Button && proxy.name().await? == "Commit export" {
                buttons.push(identity);
            } else {
                queue.extend(proxy.get_children().await?);
            }
        }
        let [button] = <[_; 1]>::try_from(buttons).map_err(|buttons: Vec<_>| {
            format!("Expected one fixture Commit button, saw {}", buttons.len())
        })?;
        let component = ComponentProxy::builder(conn)
            .destination(frame.bus_name.as_str())?
            .path(frame.object_path.as_str())?
            .build()
            .await?;
        let frame_active = window.get_state().await?.contains(State::Active);
        let frame_attributes = window.get_attributes().await?.into_iter().collect();
        let frame_accessible_id = window.accessible_id().await?;
        let frame_screen_extents = component.get_extents(CoordType::Screen).await?;
        Ok(Sample {
            frame,
            button,
            frame_active,
            frame_attributes,
            frame_accessible_id,
            frame_screen_extents,
        })
    }

    pub(super) fn invoke_exact(
        &self,
        identity: &Identity,
    ) -> Result<std::result::Result<bool, String>> {
        let reply = self.runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(1), async {
                let action = ActionProxy::builder(self.bus.connection())
                    .destination(identity.bus_name.as_str())?
                    .path(identity.object_path.as_str())?
                    .cache_properties(CacheProperties::No)
                    .build()
                    .await?;
                action.do_action(0).await
            })
            .await
        })?;
        Ok(reply.map_err(|error| error.to_string()))
    }

    pub(super) fn stale_state(&self, identity: &Identity) -> Result<String> {
        Ok(self.runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(1), async {
                match identity.accessible(self.bus.connection()).await {
                    Ok(proxy) => match proxy.get_state().await {
                        Ok(state) if state.contains(State::Defunct) => "defunct".to_owned(),
                        Ok(state) if state.is_empty() => "empty state".to_owned(),
                        Ok(state) => format!("reported state: {state:?}"),
                        Err(error) => error.to_string(),
                    },
                    Err(error) => error.to_string(),
                }
            })
            .await
        })?)
    }
}
