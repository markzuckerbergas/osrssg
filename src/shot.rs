//! `--shot <path.png>`: run the game without a window, render [`FRAMES`] frames into an image,
//! save it and exit. The exit code is 0 only if the file was written and shows something.
//!
//! Nothing is drawn to the screen, so the picture is the same whether the display is on, asleep
//! or locked. A window capture is black in the last two cases.

use std::{path::PathBuf, time::Duration};

use bevy::{
    app::{PluginGroupBuilder, ScheduleRunnerPlugin},
    camera::RenderTarget,
    prelude::*,
    render::{
        render_resource::TextureFormat,
        view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured},
        RenderPlugin,
    },
    window::ExitCondition,
    winit::WinitPlugin,
};

use osrssg::view::camera::MainCamera;

/// Long enough for the scene's assets to load and the first animation frames to play.
pub const FRAMES: u32 = 120;
/// How long to wait for the renderer to hand the picture back before giving up.
const WAIT_FRAMES: u32 = 600;
const SIZE: UVec2 = UVec2::new(1280, 720);
/// Bytes per pixel of the image the camera renders into.
const PIXEL: usize = 4;

#[derive(Resource)]
struct Shot {
    path: PathBuf,
    image: Handle<Image>,
}

/// The path after `--shot`, if the option was given. Deletes a file already at that path, so
/// that a picture from an earlier run can never pass for this run's.
pub fn path_from_args() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--shot" {
            let Some(path) = args.next().map(PathBuf::from) else {
                eprintln!("--shot needs a file path, for example: --shot out.png");
                std::process::exit(2);
            };
            match std::fs::remove_file(&path) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                    eprintln!("--shot cannot replace {}: {err}", path.display());
                    std::process::exit(2);
                }
                _ => return Some(path),
            }
        }
    }
    None
}

/// Bevy without a window: a plain loop at 60 updates a second drives the app instead of winit.
pub fn engine() -> PluginGroupBuilder {
    DefaultPlugins
        .set(WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            ..default()
        })
        .set(RenderPlugin {
            // Every pipeline is ready on the frame that first needs it, so nothing is missing
            // from the picture because a shader was still compiling.
            synchronous_pipeline_compilation: true,
            ..default()
        })
        .disable::<WinitPlugin>()
        .add(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
}

pub fn plugin(app: &mut App, path: PathBuf) {
    let image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            SIZE.x,
            SIZE.y,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    app.insert_resource(Shot { path, image })
        .add_systems(PostStartup, render_into_image)
        .add_systems(Last, take_picture);
}

/// Points the game's camera at the image. The UI follows it: with no window there is no other
/// camera for it to choose.
fn render_into_image(
    mut commands: Commands,
    camera: Single<Entity, With<MainCamera>>,
    shot: Res<Shot>,
) {
    commands
        .entity(*camera)
        .insert(RenderTarget::from(shot.image.clone()));
}

fn take_picture(
    mut commands: Commands,
    mut frame: Local<u32>,
    shot: Res<Shot>,
    mut exit: MessageWriter<AppExit>,
) {
    *frame += 1;
    if *frame == FRAMES {
        commands
            .spawn(Screenshot::image(shot.image.clone()))
            .observe(save_and_exit);
    } else if *frame == FRAMES + WAIT_FRAMES {
        error!("--shot: the renderer returned no picture within {WAIT_FRAMES} frames");
        exit.write(AppExit::error());
    }
}

fn save_and_exit(
    captured: On<ScreenshotCaptured>,
    shot: Res<Shot>,
    mut exit: MessageWriter<AppExit>,
) {
    if captured.image.data.as_deref().is_none_or(is_one_colour) {
        error!("--shot: the picture is blank (every pixel has the same colour); nothing was saved");
        exit.write(AppExit::error());
        return;
    }
    save_to_disk(shot.path.clone())(captured);
    // `save_to_disk` reports a failed write only in the log, so look for the file.
    exit.write(if shot.path.is_file() {
        AppExit::Success
    } else {
        AppExit::error()
    });
}

/// True when no pixel differs from the first one, as in a picture of nothing.
fn is_one_colour(data: &[u8]) -> bool {
    let (pixels, _) = data.as_chunks::<PIXEL>();
    pixels.iter().all(|pixel| pixel == &pixels[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_of_one_colour_is_blank() {
        assert!(is_one_colour(&[]));
        assert!(is_one_colour(&[0; 4 * PIXEL]));
        assert!(is_one_colour(&[7, 8, 9, 255].repeat(4)));
    }

    #[test]
    fn a_picture_with_one_different_pixel_is_not_blank() {
        let mut data = [7, 8, 9, 255].repeat(4);
        data[2 * PIXEL + 1] = 0;
        assert!(!is_one_colour(&data));
    }
}
