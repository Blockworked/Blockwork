//! Wayland desktop frames from one held ScreenCast portal stream, copying
//! only the areas the compositor marks as damaged into a kept frame.
//!
//! Built only with the `portal-stream` feature, and not yet tried on a real
//! session. The first use shows the portal's share dialog; a restore token
//! skips it after that until the user revokes it.

use super::Image;
use super::damage::Area;
use ashpd::desktop::PersistMode;
use ashpd::desktop::screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType};
use pipewire as pw;
use pw::spa;
use spa::buffer::meta::{MetaHeader, MetaHeaderFlags, MetaVideoDamage};
use spa::param::video::{VideoFormat, VideoInfoRaw};
use spa::pod::{Object, Pod, Property, Value, serialize::PodSerializer};
use spa::utils::{Choice, ChoiceEnum, ChoiceFlags, Id};
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// What the stream thread shares with captures.
struct Shared {
    /// The monitor's logical position and size, once the portal says.
    place: Option<(i32, i32, i32, i32)>,
    image: Option<Image>,
    alive: bool,
}

static STREAM: OnceLock<Arc<Mutex<Shared>>> = OnceLock::new();

/// The latest frame when the stream covers exactly `desktop` (x, y, width,
/// height in logical pixels). Starts the stream on first use; `None` until
/// its first frame, and for good once it ends.
pub(super) fn frame(desktop: (i32, i32, i32, i32)) -> Option<Image> {
    let shared = STREAM.get_or_init(|| {
        let shared = Arc::new(Mutex::new(Shared {
            place: None,
            image: None,
            alive: true,
        }));
        let thread = shared.clone();
        let started = std::thread::Builder::new()
            .name("screen-stream".into())
            .spawn(move || {
                if let Err(e) = run(&thread) {
                    tracing::warn!("Screen stream stopped: {e}");
                }
                let mut s = thread.lock().unwrap_or_else(|e| e.into_inner());
                s.alive = false;
                s.image = None;
            });
        if started.is_err() {
            shared.lock().unwrap_or_else(|e| e.into_inner()).alive = false;
        }
        shared
    });
    let s = shared.lock().unwrap_or_else(|e| e.into_inner());
    // One monitor of several can't stand in for the whole desktop.
    if !s.alive || s.place != Some(desktop) {
        return None;
    }
    s.image.clone()
}

fn token_path() -> Option<PathBuf> {
    crate::config::config_root()
        .ok()
        .map(|d| d.join("screencast-token"))
}

/// Asks the portal for one monitor and returns its PipeWire node and remote.
/// The proxy and session are returned so the share stays open.
async fn open() -> Result<(Screencast, impl Sized, u32, (i32, i32, i32, i32), OwnedFd), String> {
    let e = |e: ashpd::Error| e.to_string();
    let proxy = Screencast::new().await.map_err(e)?;
    let session = proxy.create_session(Default::default()).await.map_err(e)?;
    let token = token_path().and_then(|p| std::fs::read_to_string(p).ok());
    proxy
        .select_sources(
            &session,
            SelectSourcesOptions::default()
                .set_cursor_mode(CursorMode::Hidden)
                .set_sources(ashpd::enumflags2::BitFlags::from(SourceType::Monitor))
                .set_multiple(false)
                .set_persist_mode(PersistMode::ExplicitlyRevoked)
                .set_restore_token(token.as_deref()),
        )
        .await
        .map_err(e)?;
    let streams = proxy
        .start(&session, None, Default::default())
        .await
        .map_err(e)?
        .response()
        .map_err(e)?;
    if let (Some(token), Some(path)) = (streams.restore_token(), token_path()) {
        let _ = std::fs::write(path, token);
    }
    let stream = streams.streams().first().ok_or("no stream was shared")?;
    let (x, y) = stream.position().unwrap_or((0, 0));
    let (w, h) = stream.size().ok_or("the stream has no size")?;
    let fd = proxy
        .open_pipe_wire_remote(&session, Default::default())
        .await
        .map_err(e)?;
    Ok((proxy, session, stream.pipe_wire_node_id(), (x, y, w, h), fd))
}

/// Per-stream state on the PipeWire thread.
struct Frames {
    shared: Arc<Mutex<Shared>>,
    format: VideoInfoRaw,
    seq: Option<u64>,
}

fn run(shared: &Arc<Mutex<Shared>>) -> Result<(), String> {
    let (_proxy, _session, node, place, fd) = futures_lite::future::block_on(open())?;
    shared.lock().unwrap_or_else(|e| e.into_inner()).place = Some(place);

    pw::init();
    let e = |e: pw::Error| e.to_string();
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(e)?;
    let context = pw::context::ContextRc::new(&mainloop, None).map_err(e)?;
    let core = context.connect_fd_rc(fd, None).map_err(e)?;
    let stream = pw::stream::StreamRc::new(
        core,
        "blockwork-screen",
        pw::properties::properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )
    .map_err(e)?;

    let quit = mainloop.clone();
    let _listener = stream
        .add_local_listener_with_user_data(Frames {
            shared: shared.clone(),
            format: VideoInfoRaw::default(),
            seq: None,
        })
        .state_changed(move |_, _, _, new| {
            if matches!(
                new,
                pw::stream::StreamState::Error(_) | pw::stream::StreamState::Unconnected
            ) {
                quit.quit();
            }
        })
        .param_changed(|stream, frames, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() || frames.format.parse(param).is_err() {
                return;
            }
            // A new size or format starts over from a full frame.
            frames.seq = None;
            frames
                .shared
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .image = None;
            let header = meta(
                spa::sys::SPA_META_Header,
                Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::None(size_of::<spa::sys::spa_meta_header>() as i32),
                ),
            );
            let region = size_of::<spa::sys::spa_meta_region>() as i32;
            let damage = meta(
                spa::sys::SPA_META_VideoDamage,
                Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Range {
                        default: region * 16,
                        min: region,
                        max: region * 16,
                    },
                ),
            );
            let (Some(header), Some(damage)) = (header, damage) else {
                return;
            };
            let mut params = [header.as_slice(), damage.as_slice()].map(|b| Pod::from_bytes(b));
            if let [Some(h), Some(d)] = &mut params {
                let _ = stream.update_params(&mut [h, d]);
            }
        })
        .process(|stream, frames| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let (width, height) = (frames.format.size().width, frames.format.size().height);
            let header = buffer
                .find_meta::<MetaHeader>()
                .map(|h| (h.seq(), h.flags()));
            let damage: Option<Vec<Area>> = buffer.find_meta::<MetaVideoDamage>().map(|d| {
                d.iter()
                    .filter(|r| r.is_valid())
                    .filter_map(|r| {
                        let (p, s) = (r.position(), r.size());
                        clip((p.x, p.y, s.width, s.height), width, height)
                    })
                    .collect()
            });
            let order = match frames.format.format() {
                VideoFormat::BGRx | VideoFormat::BGRA => [2, 1, 0],
                VideoFormat::RGBx | VideoFormat::RGBA => [0, 1, 2],
                _ => return,
            };
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let (size, offset, stride) = {
                let chunk = data.chunk();
                (
                    chunk.size() as usize,
                    chunk.offset() as usize,
                    chunk.stride(),
                )
            };
            if size == 0 || stride <= 0 {
                return;
            }
            let Some(bytes) = data.data() else { return };
            let Some(bytes) = bytes.get(offset..offset + size) else {
                return;
            };
            // A skipped or broken frame leaves the kept copy unknown.
            let gap = match header {
                Some((seq, flags)) => {
                    let gap = frames.seq.is_none_or(|last| seq != last.wrapping_add(1))
                        || flags.intersects(MetaHeaderFlags::CORRUPTED | MetaHeaderFlags::DISCONT);
                    frames.seq = Some(seq);
                    gap
                }
                None => true,
            };
            let mut s = frames.shared.lock().unwrap_or_else(|e| e.into_inner());
            let kept = s
                .image
                .take()
                .filter(|i| (i.width, i.height) == (width, height) && !gap);
            let areas = match (&kept, damage) {
                (Some(_), Some(areas)) if !areas.is_empty() => areas,
                _ => vec![Area {
                    x: 0,
                    y: 0,
                    width,
                    height,
                }],
            };
            let mut image = kept.unwrap_or_else(|| Image::new(width, height));
            for area in areas {
                copy(bytes, stride as usize, order, &mut image, area);
            }
            s.image = Some(image);
        })
        .register()
        .map_err(e)?;

    let format = format_pod().ok_or("couldn't build the stream format")?;
    let mut params = [Pod::from_bytes(&format).ok_or("bad stream format")?];
    stream
        .connect(
            spa::utils::Direction::Input,
            Some(node),
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(e)?;
    mainloop.run();
    Err("the portal ended the stream".into())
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

/// Raw 8-bit RGB frames in shared memory, any size and rate.
fn format_pod() -> Option<Vec<u8>> {
    use spa::param::format::{FormatProperties, MediaSubtype, MediaType};
    let object = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(FormatProperties::MediaType, Id, MediaType::Video),
        spa::pod::property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
        spa::pod::property!(
            FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::BGRx,
            VideoFormat::BGRx,
            VideoFormat::BGRA,
            VideoFormat::RGBx,
            VideoFormat::RGBA
        ),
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
    serialize(object)
}

fn clip((x, y, w, h): (i32, i32, u32, u32), width: u32, height: u32) -> Option<Area> {
    let (x0, y0) = (x.max(0) as u32, y.max(0) as u32);
    let x1 = (i64::from(x) + i64::from(w)).clamp(0, width.into()) as u32;
    let y1 = (i64::from(y) + i64::from(h)).clamp(0, height.into()) as u32;
    (x1 > x0 && y1 > y0).then_some(Area {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// Copies `area` of a 4-byte-per-pixel frame into `image` as RGBA.
fn copy(src: &[u8], stride: usize, order: [usize; 3], image: &mut Image, area: Area) {
    let width = image.width as usize;
    for y in area.y as usize..(area.y + area.height) as usize {
        let from = y * stride + area.x as usize * 4;
        let Some(row) = src.get(from..from + area.width as usize * 4) else {
            return;
        };
        let to = (y * width + area.x as usize) * 4;
        for (d, s) in image.rgba[to..to + row.len()]
            .chunks_exact_mut(4)
            .zip(row.chunks_exact(4))
        {
            d.copy_from_slice(&[s[order[0]], s[order[1]], s[order[2]], 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_is_clipped_to_the_frame() {
        assert_eq!(
            clip((-4, 2, 10, 100), 20, 10),
            Some(Area {
                x: 0,
                y: 2,
                width: 6,
                height: 8
            })
        );
        assert_eq!(clip((25, 0, 4, 4), 20, 10), None);
    }

    #[test]
    fn copies_only_the_damaged_area_from_bgrx() {
        let (w, h, stride) = (4u32, 3u32, 20usize);
        let mut src = vec![0u8; stride * h as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                src[y * stride + x * 4..][..4].copy_from_slice(&[1, 2, 3, 0]);
            }
        }
        let mut image = Image::new(w, h);
        let area = Area {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
        };
        copy(&src, stride, [2, 1, 0], &mut image, area);
        assert_eq!(image.pixel(1, 1), [3, 2, 1]);
        assert_eq!(image.pixel(2, 1), [3, 2, 1]);
        assert_eq!(image.pixel(0, 1), [0, 0, 0]);
        assert_eq!(image.pixel(1, 0), [0, 0, 0]);
    }
}
