//! Wayland desktop frames from one held ScreenCast portal stream, copying
//! only the areas the compositor marks as damaged into a kept frame.
//!
//! Built only with the `portal-stream` feature, and not yet tried on a real
//! desktop. The first use shows the portal's share dialog; a restore token
//! skips it after that until the user revokes it.

use super::Image;
use super::hdr::{Color, Primaries, Transfer};
use super::held_stream::{Bounds, Ended, Held, Incoming, Layout, clip};
use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
use ashpd::desktop::{PersistMode, ResponseError, Session};
use futures_lite::StreamExt;
use pipewire as pw;
use pw::spa;
use pw::stream::StreamState;
use spa::buffer::ChunkFlags;
use spa::buffer::meta::{MetaHeader, MetaHeaderFlags, MetaVideoDamage};
use spa::param::video::{VideoFormat, VideoInfoRaw};
use spa::pod::{Object, Pod, Property, PropertyFlags, Value, serialize::PodSerializer};
use spa::utils::{Choice, ChoiceEnum, ChoiceFlags, Id};
use std::cell::RefCell;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

type Shared = Arc<Mutex<Held>>;

static STREAM: OnceLock<Shared> = OnceLock::new();

/// How often the stream thread looks for a reason to stop.
const CHECK: Duration = Duration::from_millis(500);

fn lock(shared: &Shared) -> MutexGuard<'_, Held> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

/// The latest frame when one stream covers exactly `desktop` (`None` when
/// there are several monitors). Starts the stream on first use; `None` until
/// its first frame, so callers fall back to a screenshot.
pub(super) fn frame(desktop: Option<Bounds>) -> Option<Image> {
    let now = Instant::now();
    let shared = STREAM.get_or_init(|| Arc::new(Mutex::new(Held::new(now))));
    let (image, start) = lock(shared).take(desktop, now);
    if start {
        let thread = shared.clone();
        let started = std::thread::Builder::new()
            .name("screen-stream".into())
            .spawn(move || {
                let why = run(&thread);
                match &why {
                    Ended::Idle => tracing::debug!("Screen stream closed: {why}"),
                    _ => tracing::warn!("Screen stream stopped, using screenshots: {why}"),
                }
                lock(&thread).ended(&why, Instant::now());
            });
        if let Err(e) = started {
            lock(shared).ended(&Ended::Failed(e.to_string()), now);
        }
    }
    // Copied after the lock is gone, so the stream isn't held up.
    image.map(Arc::unwrap_or_clone)
}

fn token_path() -> Option<PathBuf> {
    crate::config::config_root()
        .ok()
        .map(|d| d.join("screencast-token"))
}

/// Tokens work once, so each start replaces the last one. It lets its holder
/// record the screen, so only the user may read it.
fn save_token(token: Option<&str>) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let Some(path) = token_path() else { return };
    let _ = std::fs::remove_file(&path);
    let Some(token) = token else { return };
    let saved = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut file| file.write_all(token.as_bytes()));
    if let Err(e) = saved {
        tracing::warn!("Couldn't save the screen sharing token: {e}");
    }
}

fn ended(error: ashpd::Error) -> Ended {
    match error {
        ashpd::Error::Response(ResponseError::Cancelled) => Ended::Refused,
        error => Ended::Failed(error.to_string()),
    }
}

/// Asks the portal for one monitor on `session` and returns its PipeWire node
/// and remote.
async fn open(
    shared: &Shared,
    proxy: &Screencast,
    session: &Session<Screencast>,
) -> Result<(u32, OwnedFd), Ended> {
    let token = token_path().and_then(|p| std::fs::read_to_string(p).ok());
    lock(shared).set_restorable(token.is_some());
    let hidden = proxy
        .available_cursor_modes()
        .await
        .is_ok_and(|modes| modes.contains(CursorMode::Hidden));
    proxy
        .select_sources(
            session,
            SelectSourcesOptions::default()
                .set_cursor_mode(hidden.then_some(CursorMode::Hidden))
                .set_sources(ashpd::enumflags2::BitFlags::from(SourceType::Monitor))
                .set_multiple(false)
                .set_persist_mode(PersistMode::ExplicitlyRevoked)
                .set_restore_token(token.as_deref()),
        )
        .await
        .and_then(|request| request.response())
        .map_err(ended)?;
    let streams = proxy
        .start(session, None, Default::default())
        .await
        .and_then(|request| request.response())
        .map_err(ended)?;
    save_token(streams.restore_token());
    let missing = |what: &str| Ended::Unusable(format!("the portal shared {what}"));
    let stream = streams
        .streams()
        .first()
        .ok_or_else(|| missing("no stream"))?;
    let (x, y) = stream.position().unwrap_or((0, 0));
    let (w, h) = stream
        .size()
        .ok_or_else(|| missing("a stream without a size"))?;
    {
        let mut held = lock(shared);
        held.set_restorable(streams.restore_token().is_some());
        held.opened((x, y, w, h));
    }
    let fd = proxy
        .open_pipe_wire_remote(session, Default::default())
        .await
        .map_err(ended)?;
    Ok((stream.pipe_wire_node_id(), fd))
}

fn run(shared: &Shared) -> Ended {
    futures_lite::future::block_on(async {
        let proxy = match Screencast::new().await {
            Ok(proxy) => proxy,
            Err(e) => return ended(e),
        };
        let session = match proxy.create_session(Default::default()).await {
            Ok(session) => session,
            Err(e) => return ended(e),
        };
        let why = share(shared, &proxy, &session).await;
        // The D-Bus connection outlives this, so the share has to be closed.
        let _ = session.close().await;
        why
    })
}

async fn share(shared: &Shared, proxy: &Screencast, session: &Session<Screencast>) -> Ended {
    // Subscribed first, so a share stopped right away isn't missed.
    let closed = match session.receive_closed().await {
        Ok(closed) => closed,
        Err(e) => return ended(e),
    };
    let mut closed = std::pin::pin!(closed);
    let (node, fd) = match open(shared, proxy, session).await {
        Ok(opened) => opened,
        Err(why) => return why,
    };
    let stopped =
        || futures_lite::future::block_on(futures_lite::future::poll_once(closed.next())).is_some();
    match receive(shared, fd, node, stopped) {
        Ok(why) => why,
        Err(e) => Ended::Failed(e.to_string()),
    }
}

/// Keeps the newest frame of PipeWire node `node` until the stream ends.
/// `stopped` says whether the user ended the share.
fn receive(
    shared: &Shared,
    fd: OwnedFd,
    node: u32,
    mut stopped: impl FnMut() -> bool,
) -> Result<Ended, pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context.connect_fd_rc(fd, None)?;
    let failed: Rc<RefCell<Option<String>>> = Rc::default();
    let core_failed = failed.clone();
    // Without this, a PipeWire restart would leave the last frame up for good.
    let _core_listener = core
        .add_listener_local()
        .error(move |id, _, _, message| {
            if id == pw::core::PW_ID_CORE {
                *core_failed.borrow_mut() = Some(format!("PipeWire: {message}"));
            }
        })
        .register();
    let stream = pw::stream::StreamRc::new(
        core.clone(),
        "blockwork-screen",
        pw::properties::properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )?;

    let stream_failed = failed.clone();
    let _listener = stream
        .add_local_listener_with_user_data(shared.clone())
        .state_changed(move |_, shared, _, new| {
            lock(shared).set_streaming(matches!(new, StreamState::Streaming));
            match new {
                StreamState::Error(e) => *stream_failed.borrow_mut() = Some(e),
                StreamState::Unconnected => {
                    *stream_failed.borrow_mut() = Some("the stream was disconnected".into());
                }
                _ => {}
            }
        })
        .param_changed(|stream, shared, id, param| {
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            let Some(param) = param else {
                return lock(shared).forget();
            };
            lock(shared).set_layout(layout(param));
            let params = [
                buffers(),
                meta(
                    spa::sys::SPA_META_Header,
                    Choice(
                        ChoiceFlags::empty(),
                        ChoiceEnum::None(size_of::<spa::sys::spa_meta_header>() as i32),
                    ),
                ),
                damage_meta(),
            ];
            let mut params: Vec<&Pod> = params
                .iter()
                .flatten()
                .filter_map(|bytes| Pod::from_bytes(bytes))
                .collect();
            if let Err(e) = stream.update_params(&mut params) {
                tracing::warn!("Couldn't set up the screen stream's buffers: {e}");
            }
        })
        .process(|stream, shared| {
            // Only the newest frame counts. One without pixels says that
            // nothing but the cursor changed.
            let (mut newest, mut gap) = (None, false);
            while let Some(mut buffer) = stream.dequeue_buffer() {
                let has_pixels = buffer
                    .datas_mut()
                    .first()
                    .is_some_and(|data| data.chunk().size() > 0);
                if has_pixels {
                    gap |= newest.replace(buffer).is_some();
                }
            }
            if let Some(buffer) = newest {
                keep(&mut lock(shared), buffer, gap);
            }
        })
        .register()?;

    let formats = [plain_format(), hdr_format()];
    let mut params: Vec<&Pod> = formats
        .iter()
        .flatten()
        .filter_map(|bytes| Pod::from_bytes(bytes))
        .collect();
    stream.connect(
        spa::utils::Direction::Input,
        Some(node),
        pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    loop {
        mainloop.loop_().iterate(pw::loop_::Timeout::Finite(CHECK));
        // Stopping the share also breaks the stream, so ask about it first.
        if stopped() {
            return Ok(Ended::Refused);
        }
        if let Some(why) = lock(shared).should_end(Instant::now()) {
            return Ok(why);
        }
        if let Some(e) = failed.borrow_mut().take() {
            // The word that the user stopped the share can come a little later.
            std::thread::sleep(CHECK);
            return Ok(if stopped() {
                Ended::Refused
            } else {
                Ended::Failed(e)
            });
        }
    }
}

/// The frame layout in a negotiated format, if its colors can be read.
fn layout(param: &Pod) -> Result<Layout, String> {
    let mut format = VideoInfoRaw::default();
    format
        .parse(param)
        .map_err(|e| format!("unreadable stream format: {e}"))?;
    let (bits, shifts) = match format.format() {
        VideoFormat::BGRx | VideoFormat::BGRA => (8, [16, 8, 0]),
        VideoFormat::RGBx | VideoFormat::RGBA => (8, [0, 8, 16]),
        VideoFormat::xRGB_210LE | VideoFormat::ARGB_210LE => (10, [20, 10, 0]),
        VideoFormat::xBGR_210LE | VideoFormat::ABGR_210LE => (10, [0, 10, 20]),
        VideoFormat::RGBx_102LE | VideoFormat::RGBA_102LE => (10, [22, 12, 2]),
        VideoFormat::BGRx_102LE | VideoFormat::BGRA_102LE => (10, [2, 12, 22]),
        other => return Err(format!("unsupported pixel format {other:?}")),
    };
    // Most desktops leave these out for plain 8-bit sRGB. Anything else has
    // to say what it is: a wrong guess would never match a saved image.
    let transfer = match format.transfer_function() {
        spa::sys::SPA_VIDEO_TRANSFER_UNKNOWN if bits == 8 => Transfer::Srgb,
        spa::sys::SPA_VIDEO_TRANSFER_SRGB
        | spa::sys::SPA_VIDEO_TRANSFER_GAMMA22
        | spa::sys::SPA_VIDEO_TRANSFER_BT709
        | spa::sys::SPA_VIDEO_TRANSFER_BT601
        | spa::sys::SPA_VIDEO_TRANSFER_BT2020_10
        | spa::sys::SPA_VIDEO_TRANSFER_BT2020_12 => Transfer::Srgb,
        spa::sys::SPA_VIDEO_TRANSFER_SMPTE2084 => Transfer::Pq,
        spa::sys::SPA_VIDEO_TRANSFER_ARIB_STD_B67 => Transfer::Hlg,
        spa::sys::SPA_VIDEO_TRANSFER_GAMMA10 => Transfer::Linear,
        other => return Err(format!("unsupported stream transfer function {other}")),
    };
    let primaries = match format.color_primaries() {
        spa::sys::SPA_VIDEO_COLOR_PRIMARIES_UNKNOWN if bits == 8 && transfer == Transfer::Srgb => {
            Primaries::Bt709
        }
        spa::sys::SPA_VIDEO_COLOR_PRIMARIES_BT709 => Primaries::Bt709,
        spa::sys::SPA_VIDEO_COLOR_PRIMARIES_BT2020 => Primaries::Bt2020,
        other => return Err(format!("unsupported stream color primaries {other}")),
    };
    // RGB is full range unless it says otherwise.
    let limited = match format.color_range() {
        spa::sys::SPA_VIDEO_COLOR_RANGE_UNKNOWN | spa::sys::SPA_VIDEO_COLOR_RANGE_0_255 => false,
        spa::sys::SPA_VIDEO_COLOR_RANGE_16_235 => true,
        other => return Err(format!("unsupported stream color range {other}")),
    };
    let size = format.size();
    if size.width == 0 || size.height == 0 {
        return Err("the stream has no size".into());
    }
    Ok(Layout {
        width: size.width,
        height: size.height,
        shifts,
        bits,
        color: Color {
            transfer,
            primaries,
            limited,
        },
    })
}

fn keep(held: &mut Held, mut buffer: pw::buffer::Buffer<'_>, gap: bool) {
    let Some(Layout { width, height, .. }) = held.layout() else {
        return;
    };
    let header = buffer.find_meta::<MetaHeader>();
    let seq = header.map(MetaHeader::seq);
    let broken = header.is_some_and(|h| {
        h.flags()
            .intersects(MetaHeaderFlags::CORRUPTED | MetaHeaderFlags::DISCONT)
    });
    let damage = buffer.find_meta::<MetaVideoDamage>().map(|d| {
        d.iter()
            .filter_map(|r| {
                let (p, s) = (r.position(), r.size());
                clip((p.x, p.y, s.width, s.height), width, height)
            })
            .collect()
    });
    let Some(data) = buffer.datas_mut().first_mut() else {
        return held.forget();
    };
    let chunk = data.chunk();
    let corrupted = chunk.flags().contains(ChunkFlags::CORRUPTED);
    let (offset, size) = (chunk.offset() as usize, chunk.size() as usize);
    let stride = usize::try_from(chunk.stride()).unwrap_or(0);
    let bytes = data.data().and_then(|b| b.get(offset..offset + size));
    match bytes {
        Some(bytes) if !corrupted => held.frame(Incoming {
            bytes,
            stride,
            seq,
            gap: gap || broken,
            damage,
        }),
        _ => held.forget(),
    }
}

fn serialize(object: Object) -> Option<Vec<u8>> {
    PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &Value::Object(object))
        .ok()
        .map(|(cursor, _)| cursor.into_inner())
}

/// Asks for metadata of `kind` on every buffer.
fn meta(kind: u32, size: Choice<i32>) -> Option<Vec<u8>> {
    serialize(Object {
        type_: spa::sys::SPA_TYPE_OBJECT_ParamMeta,
        id: spa::sys::SPA_PARAM_Meta,
        properties: vec![
            Property::new(spa::sys::SPA_PARAM_META_type, Value::Id(Id(kind))),
            Property::new(
                spa::sys::SPA_PARAM_META_size,
                Value::Choice(spa::pod::ChoiceValue::Int(size)),
            ),
        ],
    })
}

/// A property that may be any of `ids`, the first one preferred.
fn one_of(key: u32, ids: &[u32], flags: PropertyFlags) -> Property {
    let alternatives: Vec<Id> = ids.iter().copied().map(Id).collect();
    let value = Value::Choice(spa::pod::ChoiceValue::Id(Choice(
        ChoiceFlags::empty(),
        ChoiceEnum::Enum {
            default: alternatives[0],
            alternatives,
        },
    )));
    Property { key, flags, value }
}

/// 8-bit RGB, offered first: the desktop then converts HDR itself, just as
/// it does for screenshots.
fn plain_format() -> Option<Vec<u8>> {
    serialize(raw_format(&[
        VideoFormat::BGRx,
        VideoFormat::BGRA,
        VideoFormat::RGBx,
        VideoFormat::RGBA,
    ]))
}

/// 10-bit RGB that says which colors it holds. Both are mandatory, or
/// PipeWire would fill in PQ for a desktop that doesn't say.
fn hdr_format() -> Option<Vec<u8>> {
    let mut object = raw_format(&[
        VideoFormat::xRGB_210LE,
        VideoFormat::xBGR_210LE,
        VideoFormat::RGBx_102LE,
        VideoFormat::BGRx_102LE,
        VideoFormat::ARGB_210LE,
        VideoFormat::ABGR_210LE,
        VideoFormat::RGBA_102LE,
        VideoFormat::BGRA_102LE,
    ]);
    object.properties.extend([
        one_of(
            spa::sys::SPA_FORMAT_VIDEO_transferFunction,
            &[
                spa::sys::SPA_VIDEO_TRANSFER_SMPTE2084,
                spa::sys::SPA_VIDEO_TRANSFER_ARIB_STD_B67,
                spa::sys::SPA_VIDEO_TRANSFER_GAMMA10,
                spa::sys::SPA_VIDEO_TRANSFER_SRGB,
                spa::sys::SPA_VIDEO_TRANSFER_GAMMA22,
                spa::sys::SPA_VIDEO_TRANSFER_BT709,
            ],
            PropertyFlags::MANDATORY,
        ),
        one_of(
            spa::sys::SPA_FORMAT_VIDEO_colorPrimaries,
            &[
                spa::sys::SPA_VIDEO_COLOR_PRIMARIES_BT2020,
                spa::sys::SPA_VIDEO_COLOR_PRIMARIES_BT709,
            ],
            PropertyFlags::MANDATORY,
        ),
    ]);
    serialize(object)
}

/// Raw frames in shared memory, any size and rate.
fn raw_format(formats: &[VideoFormat]) -> Object {
    use spa::param::format::{FormatProperties, MediaSubtype, MediaType};
    let ids: Vec<u32> = formats.iter().map(|format| format.as_raw()).collect();
    let mut object = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(FormatProperties::MediaType, Id, MediaType::Video),
        spa::pod::property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
        spa::pod::property!(
            FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle {
                width: 1920,
                height: 1080
            },
            spa::utils::Rectangle {
                width: 1,
                height: 1
            },
            spa::utils::Rectangle {
                width: 16384,
                height: 16384
            }
        ),
        spa::pod::property!(
            FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 30, denom: 1 },
            spa::utils::Fraction { num: 0, denom: 1 },
            spa::utils::Fraction {
                num: 1000,
                denom: 1
            }
        ),
    );
    object.properties.push(one_of(
        FormatProperties::VideoFormat.as_raw(),
        &ids,
        PropertyFlags::empty(),
    ));
    object
}

/// Buffers in shared memory. A GPU buffer could be read while it's drawn.
fn buffers() -> Option<Vec<u8>> {
    let types = 1 << spa::sys::SPA_DATA_MemFd | 1 << spa::sys::SPA_DATA_MemPtr;
    serialize(Object {
        type_: spa::sys::SPA_TYPE_OBJECT_ParamBuffers,
        id: spa::sys::SPA_PARAM_Buffers,
        properties: vec![Property::new(
            spa::sys::SPA_PARAM_BUFFERS_dataType,
            Value::Choice(spa::pod::ChoiceValue::Int(Choice(
                ChoiceFlags::empty(),
                ChoiceEnum::Flags {
                    default: types,
                    flags: vec![],
                },
            ))),
        )],
    })
}

fn damage_meta() -> Option<Vec<u8>> {
    let region = size_of::<spa::sys::spa_meta_region>() as i32;
    meta(
        spa::sys::SPA_META_VideoDamage,
        Choice(
            ChoiceFlags::empty(),
            ChoiceEnum::Range {
                default: region * 16,
                min: region,
                max: region * 16,
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    const SIZE: (u32, u32) = (64, 48);
    const LIMIT: Duration = Duration::from_secs(10);

    /// Transfer function, primaries and range, as a desktop names them.
    type Named = (u32, u32, u32);
    const UNNAMED: Named = (0, 0, 0);
    const PQ: Named = (
        spa::sys::SPA_VIDEO_TRANSFER_SMPTE2084,
        spa::sys::SPA_VIDEO_COLOR_PRIMARIES_BT2020,
        0,
    );

    /// One fixed format, with its colors mandatory the way GNOME sends them.
    fn fixed(id: spa::param::ParamType, format: VideoFormat, named: Named) -> Vec<u8> {
        use spa::param::format::{FormatProperties, MediaSubtype, MediaType};
        let mut object = spa::pod::object!(
            spa::utils::SpaTypes::ObjectParamFormat,
            id,
            spa::pod::property!(FormatProperties::MediaType, Id, MediaType::Video),
            spa::pod::property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
            spa::pod::property!(FormatProperties::VideoFormat, Id, format),
            spa::pod::property!(
                FormatProperties::VideoSize,
                Rectangle,
                spa::utils::Rectangle {
                    width: SIZE.0,
                    height: SIZE.1
                }
            ),
            spa::pod::property!(
                FormatProperties::VideoFramerate,
                Fraction,
                spa::utils::Fraction { num: 0, denom: 1 }
            ),
        );
        for (key, value) in [
            (spa::sys::SPA_FORMAT_VIDEO_transferFunction, named.0),
            (spa::sys::SPA_FORMAT_VIDEO_colorPrimaries, named.1),
            (spa::sys::SPA_FORMAT_VIDEO_colorRange, named.2),
        ] {
            if value != 0 {
                object.properties.push(Property {
                    key,
                    flags: PropertyFlags::MANDATORY,
                    value: Value::Id(Id(value)),
                });
            }
        }
        serialize(object).unwrap()
    }

    fn parsed(format: VideoFormat, named: Named) -> Result<Layout, String> {
        let bytes = fixed(spa::param::ParamType::Format, format, named);
        layout(Pod::from_bytes(&bytes).unwrap())
    }

    #[test]
    fn formats_are_read_or_refused() {
        use spa::sys::*;
        let srgb = (SPA_VIDEO_TRANSFER_SRGB, SPA_VIDEO_COLOR_PRIMARIES_BT709, 0);
        let expected = |shifts, bits, color| {
            Ok(Layout {
                width: SIZE.0,
                height: SIZE.1,
                shifts,
                bits,
                color,
            })
        };
        for named in [UNNAMED, srgb] {
            for (format, shifts) in [
                (VideoFormat::BGRx, [16, 8, 0]),
                (VideoFormat::RGBA, [0, 8, 16]),
            ] {
                assert_eq!(parsed(format, named), expected(shifts, 8, Color::SRGB));
            }
        }
        let pq = Color {
            transfer: Transfer::Pq,
            primaries: Primaries::Bt2020,
            limited: false,
        };
        for (format, shifts) in [
            (VideoFormat::xRGB_210LE, [20, 10, 0]),
            (VideoFormat::ABGR_210LE, [0, 10, 20]),
            (VideoFormat::RGBx_102LE, [22, 12, 2]),
            (VideoFormat::BGRA_102LE, [2, 12, 22]),
        ] {
            assert_eq!(parsed(format, PQ), expected(shifts, 10, pq));
        }
        let limited = Color {
            transfer: Transfer::Hlg,
            limited: true,
            ..pq
        };
        let named = (
            SPA_VIDEO_TRANSFER_ARIB_STD_B67,
            PQ.1,
            SPA_VIDEO_COLOR_RANGE_16_235,
        );
        assert_eq!(
            parsed(VideoFormat::xRGB_210LE, named),
            expected([20, 10, 0], 10, limited)
        );
        for (format, named) in [
            (VideoFormat::NV12, srgb),
            (VideoFormat::RGBA_F16, PQ),
            // 10 bits, or HDR, without saying which colors.
            (VideoFormat::xRGB_210LE, UNNAMED),
            (VideoFormat::xRGB_210LE, (PQ.0, 0, 0)),
            (VideoFormat::BGRx, (PQ.0, 0, 0)),
            (VideoFormat::BGRx, (SPA_VIDEO_TRANSFER_LOG100, PQ.1, 0)),
            (
                VideoFormat::xRGB_210LE,
                (PQ.0, SPA_VIDEO_COLOR_PRIMARIES_ADOBERGB, 0),
            ),
        ] {
            assert!(parsed(format, named).is_err(), "{format:?} {named:?}");
        }
    }

    #[test]
    fn the_stream_parameters_are_valid() {
        for bytes in [plain_format(), hdr_format(), buffers(), damage_meta()] {
            assert!(Pod::from_bytes(&bytes.unwrap()).is_some());
        }
    }

    /// A PipeWire of its own in a temporary folder.
    struct Server {
        child: Child,
        dir: PathBuf,
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn until<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + LIMIT;
        loop {
            if let Some(found) = check() {
                return found;
            }
            assert!(Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    impl Server {
        fn start() -> Self {
            let dir = std::env::temp_dir().join(format!("blockwork-pw-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&dir).unwrap();
            let config = dir.join("private.conf");
            std::fs::write(
                &config,
                r#"
context.properties = { core.daemon = true core.name = pipewire-0 support.dbus = false }
context.spa-libs = { support.* = support/libspa-support }
context.modules = [
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-metadata }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-access }
    { name = libpipewire-module-link-factory }
]
"#,
            )
            .unwrap();
            let child = Command::new("pipewire")
                .arg("-c")
                .arg(&config)
                .env("PIPEWIRE_RUNTIME_DIR", &dir)
                .env("XDG_RUNTIME_DIR", &dir)
                .env_remove("DBUS_SESSION_BUS_ADDRESS")
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let server = Server { child, dir };
            until("PipeWire's socket", || {
                UnixStream::connect(server.socket()).ok()
            });
            server
        }

        fn socket(&self) -> PathBuf {
            self.dir.join("pipewire-0")
        }

        /// What a session manager would do on a desktop.
        fn link(&self) {
            let run = |args: &[&str]| {
                let out = Command::new("pw-link")
                    .args(args)
                    .env("PIPEWIRE_RUNTIME_DIR", &self.dir)
                    .env("XDG_RUNTIME_DIR", &self.dir)
                    .output()
                    .unwrap();
                String::from_utf8_lossy(&out.stdout).trim().to_string()
            };
            // Each side has exactly one port.
            let port =
                |flag: &str| until("a port", || run(&[flag]).lines().next().map(str::to_string));
            let (from, to) = (port("-o"), port("-i"));
            run(&[&from, &to]);
        }
    }

    /// Offers `formats` and streams frames of one pixel value, 50 a second,
    /// until `stop`.
    fn monitor(socket: &Path, formats: Vec<Vec<u8>>, color: Arc<AtomicU32>, stop: Arc<AtomicBool>) {
        let fd = UnixStream::connect(socket).unwrap().into();
        pw::init();
        let mainloop = pw::main_loop::MainLoopRc::new(None).unwrap();
        let context = pw::context::ContextRc::new(&mainloop, None).unwrap();
        let core = context.connect_fd_rc(fd, None).unwrap();
        let stream = pw::stream::StreamRc::new(
            core,
            "fixture-monitor",
            pw::properties::properties! { *pw::keys::MEDIA_CLASS => "Video/Source" },
        )
        .unwrap();
        let _listener = stream
            .add_local_listener::<()>()
            .param_changed(|stream, (), id, param| {
                if id != spa::param::ParamType::Format.as_raw() || param.is_none() {
                    return;
                }
                let int = |key, value| Property::new(key, Value::Int(value));
                let stride = SIZE.0 as i32 * 4;
                let bytes = serialize(Object {
                    type_: spa::sys::SPA_TYPE_OBJECT_ParamBuffers,
                    id: spa::sys::SPA_PARAM_Buffers,
                    properties: vec![
                        int(spa::sys::SPA_PARAM_BUFFERS_buffers, 4),
                        int(spa::sys::SPA_PARAM_BUFFERS_blocks, 1),
                        int(spa::sys::SPA_PARAM_BUFFERS_size, stride * SIZE.1 as i32),
                        int(spa::sys::SPA_PARAM_BUFFERS_stride, stride),
                    ],
                })
                .unwrap();
                stream
                    .update_params(&mut [Pod::from_bytes(&bytes).unwrap()])
                    .unwrap();
            })
            .process(move |stream, ()| {
                let Some(mut buffer) = stream.dequeue_buffer() else {
                    return;
                };
                let data = &mut buffer.datas_mut()[0];
                let pixel = color.load(Ordering::Relaxed).to_le_bytes();
                for out in data.data().unwrap().as_chunks_mut::<4>().0 {
                    *out = pixel;
                }
                let chunk = data.chunk_mut();
                *chunk.stride_mut() = SIZE.0 as i32 * 4;
                *chunk.size_mut() = SIZE.0 * SIZE.1 * 4;
            })
            .register()
            .unwrap();
        let mut formats: Vec<&Pod> = formats
            .iter()
            .map(|bytes| Pod::from_bytes(bytes).unwrap())
            .collect();
        stream
            .connect(
                spa::utils::Direction::Output,
                None,
                pw::stream::StreamFlags::DRIVER | pw::stream::StreamFlags::MAP_BUFFERS,
                &mut formats,
            )
            .unwrap();
        while !stop.load(Ordering::Relaxed) {
            mainloop
                .loop_()
                .iterate(pw::loop_::Timeout::Finite(Duration::from_millis(20)));
            if matches!(stream.state(), StreamState::Streaming) {
                unsafe { pw::sys::pw_stream_trigger_process(stream.as_raw_ptr()) };
            }
        }
    }

    /// A desktop of its own that streams to `receive`.
    struct Share {
        server: Server,
        shared: Shared,
        color: Arc<AtomicU32>,
        quit: Arc<AtomicBool>,
        source: Option<std::thread::JoinHandle<()>>,
        stopped: Arc<AtomicBool>,
        receiver: Option<std::thread::JoinHandle<Ended>>,
    }

    const DESKTOP: Bounds = (0, 0, SIZE.0 as i32, SIZE.1 as i32);

    impl Share {
        fn start(formats: &[(VideoFormat, Named)], pixel: u32) -> Self {
            let server = Server::start();
            let color = Arc::new(AtomicU32::new(pixel));
            let quit = Arc::new(AtomicBool::new(false));
            let source = {
                let (socket, color, quit) = (server.socket(), color.clone(), quit.clone());
                let formats = formats
                    .iter()
                    .map(|&(format, named)| fixed(spa::param::ParamType::EnumFormat, format, named))
                    .collect();
                std::thread::spawn(move || monitor(&socket, formats, color, quit))
            };
            let shared: Shared = Arc::new(Mutex::new(Held::new(Instant::now())));
            assert!(lock(&shared).take(Some(DESKTOP), Instant::now()).1);
            lock(&shared).set_restorable(true);
            lock(&shared).opened(DESKTOP);
            let stopped = Arc::new(AtomicBool::new(false));
            let receiver = {
                let (shared, stopped) = (shared.clone(), stopped.clone());
                let fd = UnixStream::connect(server.socket()).unwrap().into();
                std::thread::spawn(move || {
                    receive(&shared, fd, pw::constants::ID_ANY, || {
                        stopped.load(Ordering::Relaxed)
                    })
                    .unwrap()
                })
            };
            server.link();
            Share {
                server,
                shared,
                color,
                quit,
                source: Some(source),
                stopped,
                receiver: Some(receiver),
            }
        }

        fn corner(&self) -> Option<[u8; 3]> {
            lock(&self.shared)
                .take(Some(DESKTOP), Instant::now())
                .0
                .map(|image| image.pixel(SIZE.0 - 1, SIZE.1 - 1))
        }

        fn wait_for(&self, color: Option<[u8; 3]>) {
            until(&format!("{color:?}"), || {
                (self.corner() == color).then_some(())
            });
        }

        fn stop_source(&mut self) {
            self.quit.store(true, Ordering::Relaxed);
            if let Some(source) = self.source.take() {
                source.join().unwrap();
            }
        }

        fn ended(&mut self) -> Ended {
            self.receiver.take().unwrap().join().unwrap()
        }
    }

    impl Drop for Share {
        fn drop(&mut self) {
            self.quit.store(true, Ordering::Relaxed);
            self.stopped.store(true, Ordering::Relaxed);
        }
    }

    #[test]
    #[ignore = "starts a private PipeWire: needs pipewire and pw-link"]
    fn frames_arrive_from_a_private_pipewire_until_it_ends() {
        for user_stops in [true, false] {
            let mut share = Share::start(&[(VideoFormat::BGRx, UNNAMED)], 0x00ff_0000);
            share.wait_for(Some([255, 0, 0]));
            share.color.store(0x0000_00ff, Ordering::Relaxed);
            share.wait_for(Some([0, 0, 255]));

            // The monitor goes away: no picture rather than the last one.
            share.stop_source();
            share.wait_for(None);

            if user_stops {
                share.stopped.store(true, Ordering::Relaxed);
            } else {
                share.server.child.kill().unwrap();
            }
            let why = share.ended();
            assert_eq!(why == Ended::Refused, user_stops, "{why:?}");
            assert_eq!(matches!(why, Ended::Failed(_)), !user_stops, "{why:?}");
        }
    }

    #[test]
    #[ignore = "starts a private PipeWire: needs pipewire and pw-link"]
    fn hdr_is_converted_from_a_private_pipewire() {
        let hdr = (VideoFormat::xRGB_210LE, PQ);
        // 594 is SDR white in PQ, 438 is sRGB 128 on that white.
        let share = Share::start(&[hdr], 594 << 20 | 594 << 10 | 594);
        share.wait_for(Some([255; 3]));
        share
            .color
            .store(438 << 20 | 438 << 10 | 438, Ordering::Relaxed);
        until("grey", || {
            let grey = share.corner()?;
            grey.iter().all(|c| c.abs_diff(128) <= 1).then_some(())
        });
        drop(share);

        // Plain colors win, even when the desktop lists them last.
        let share = Share::start(&[hdr, (VideoFormat::BGRx, UNNAMED)], 0x00ff_0000);
        share.wait_for(Some([255, 0, 0]));
        assert_eq!(lock(&share.shared).layout().map(|l| l.bits), Some(8));
        drop(share);

        // 10-bit frames that don't name their colors are never used.
        let share = Share::start(&[(VideoFormat::xRGB_210LE, UNNAMED)], 0);
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(share.corner(), None);
        assert_eq!(lock(&share.shared).layout(), None);
    }
}
