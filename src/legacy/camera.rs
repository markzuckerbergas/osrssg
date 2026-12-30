use super::types::{CameraSettings, MainCamera};
use bevy::prelude::*;

/// Handles camera movement with arrow keys and applies bounds
pub fn camera_movement(
    keys: Res<ButtonInput<KeyCode>>,
    mut cameras: Query<&mut Transform, (With<Camera>, With<MainCamera>)>,
    settings: Res<CameraSettings>,
    time: Res<Time>,
) {
    for mut transform in cameras.iter_mut() {
        let mut local_direction = Vec3::ZERO;

        // Use camera's local coordinate system for intuitive movement
        // This accounts for the camera's rotation automatically
        if keys.pressed(KeyCode::ArrowLeft) {
            local_direction.x -= 1.0; // Move left relative to camera
        }
        if keys.pressed(KeyCode::ArrowRight) {
            local_direction.x += 1.0; // Move right relative to camera
        }
        if keys.pressed(KeyCode::ArrowUp) {
            local_direction.z -= 1.0; // Move forward relative to camera
        }
        if keys.pressed(KeyCode::ArrowDown) {
            local_direction.z += 1.0; // Move backward relative to camera
        }

        if local_direction != Vec3::ZERO {
            // Transform the local direction to world space using camera rotation
            let world_direction = transform.rotation * local_direction;

            // Only use X and Z components for movement (ignore Y to prevent vertical drift)
            let movement = Vec3::new(world_direction.x, 0.0, world_direction.z).normalize()
                * settings.move_speed
                * time.delta_secs();

            let new_position = transform.translation + movement;

            // Apply camera bounds
            transform.translation = Vec3::new(
                new_position
                    .x
                    .clamp(settings.bounds_min.x, settings.bounds_max.x),
                new_position
                    .y
                    .clamp(settings.bounds_min.y, settings.bounds_max.y),
                new_position
                    .z
                    .clamp(settings.bounds_min.z, settings.bounds_max.z),
            );
        }
    }
}

/// Handles edge scrolling when mouse is near screen edges
pub fn edge_scrolling(
    windows: Query<&Window>,
    mut cameras: Query<&mut Transform, (With<Camera>, With<MainCamera>)>,
    settings: Res<CameraSettings>,
    time: Res<Time>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor_position) = window.cursor_position() else {
        return;
    };

    let window_size = Vec2::new(window.width(), window.height());
    let margin = settings.edge_scroll_margin;

    for mut transform in cameras.iter_mut() {
        let mut local_direction = Vec3::ZERO;

        // Map screen edges to camera-relative directions for consistency
        if cursor_position.x < margin {
            // Left edge of screen
            local_direction.x -= 1.0; // Move left relative to camera
        } else if cursor_position.x > window_size.x - margin {
            // Right edge of screen
            local_direction.x += 1.0; // Move right relative to camera
        }

        if cursor_position.y < margin {
            // Top edge of screen (Y=0 is top in screen coordinates)
            local_direction.z -= 1.0; // Move forward relative to camera
        } else if cursor_position.y > window_size.y - margin {
            // Bottom edge of screen
            local_direction.z += 1.0; // Move backward relative to camera
        }

        if local_direction != Vec3::ZERO {
            // Transform the local direction to world space using camera rotation
            let world_direction = transform.rotation * local_direction;

            // Only use X and Z components for movement (ignore Y to prevent vertical drift)
            let movement = Vec3::new(world_direction.x, 0.0, world_direction.z).normalize()
                * settings.edge_scroll_speed
                * time.delta_secs();

            let new_position = transform.translation + movement;

            // Apply camera bounds
            transform.translation = Vec3::new(
                new_position
                    .x
                    .clamp(settings.bounds_min.x, settings.bounds_max.x),
                new_position
                    .y
                    .clamp(settings.bounds_min.y, settings.bounds_max.y),
                new_position
                    .z
                    .clamp(settings.bounds_min.z, settings.bounds_max.z),
            );
        }
    }
}
