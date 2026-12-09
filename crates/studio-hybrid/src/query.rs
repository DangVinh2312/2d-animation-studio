//! Truy vấn dữ liệu take theo tick mà không cần bộ giải: biến đổi thế giới của đạo cụ và mặt đỡ.
//!
//! Đây là phép ĐỌC dữ liệu đã khai báo. Nguồn tay dẫn (`PropDriver::Hand`) cần lời giải FK/IK của
//! diễn viên nên các hàm ở đây trả `None` cho nó; bộ giải tính vật từ tay theo công thức ghi ở
//! [`PropDriver::Hand`].
use crate::clock::{tick_to_seconds, Tick};
use crate::library::Library;
use crate::math::{Quat, Transform, Vec3};
use crate::model::track::sample_transform;
use crate::ids::SocketRef;
use crate::model::{PropDriver, SurfaceRef, Take};

/// Biến đổi thế giới của quỹ đạo tự do sau `seconds` giây kể từ đầu khoảng nguồn:
/// `p = start.translation + v·t + ½·g·t²`, `R = exp(ω·t) · start.rotation` với `ω` là vector
/// trục×tốc độ góc (rad/giây) trong hệ thế giới.
pub fn free_motion(
    start: &Transform,
    velocity: Vec3,
    angular_velocity: Vec3,
    gravity: Vec3,
    seconds: f64,
) -> Transform {
    let spin = Quat::from_axis_angle(angular_velocity, angular_velocity.length() * seconds)
        .unwrap_or(Quat::IDENTITY);
    Transform {
        translation: start.translation
            + velocity * seconds
            + gravity * (0.5 * seconds * seconds),
        rotation: spin.mul(start.rotation).normalize().unwrap_or(start.rotation),
        scale: start.scale,
    }
}

/// Hệ thế giới của một mặt đỡ tại `tick`: mặt của sân khấu (cố định) hoặc mặt tựa của một đạo cụ
/// (đi theo đạo cụ đó). `None` nếu mặt không tồn tại, thiếu thư viện cho mặt của đạo cụ, hoặc đạo
/// cụ chủ không có biến đổi tại `tick`.
pub fn surface_frame(
    take: &Take,
    lib: Option<&Library>,
    surface: &SurfaceRef,
    tick: Tick,
) -> Option<Transform> {
    surface_frame_at(take, lib, surface, tick, take.props.len())
}

fn surface_frame_at(
    take: &Take,
    lib: Option<&Library>,
    surface: &SurfaceRef,
    tick: Tick,
    depth: usize,
) -> Option<Transform> {
    match &surface.owner {
        None => take
            .stage
            .surfaces
            .iter()
            .find(|s| s.id == surface.surface)
            .map(|s| s.frame),
        Some(owner) => {
            let face = lib?.prop_of(take, owner)?.rest_face(&surface.surface)?.frame;
            Some(prop_transform_at(take, lib, owner, tick, depth.checked_sub(1)?)?.compose(&face))
        }
    }
}

/// Biến đổi thế giới của đạo cụ `prop_id` tại `tick`, đọc từ nguồn điều khiển đang hiệu lực:
/// đường vật, mặt đỡ (kể cả mặt tựa của đạo cụ khác) hoặc quỹ đạo tự do.
///
/// `None` nếu đạo cụ không có trong take, không nguồn nào phủ `tick`, nguồn là tay dẫn (cần bộ
/// giải), hoặc chuỗi mặt đỡ tạo thành vòng (bộ kiểm báo `DRIVER_CYCLE`).
pub fn prop_transform(
    take: &Take,
    lib: Option<&Library>,
    prop_id: &str,
    tick: Tick,
) -> Option<Transform> {
    prop_transform_at(take, lib, prop_id, tick, take.props.len())
}

fn prop_transform_at(
    take: &Take,
    lib: Option<&Library>,
    prop_id: &str,
    tick: Tick,
    depth: usize,
) -> Option<Transform> {
    let span = take.prop(prop_id)?.driver_at(tick)?;
    match &span.driver {
        PropDriver::Curve { keys } => sample_transform(keys, tick),
        PropDriver::Surface { surface, offset } => {
            Some(surface_frame_at(take, lib, surface, tick, depth)?.compose(offset))
        }
        PropDriver::Hand { .. } => None,
        PropDriver::Free {
            start,
            velocity,
            angular_velocity,
            gravity,
        } => Some(free_motion(
            start,
            *velocity,
            *angular_velocity,
            *gravity,
            tick_to_seconds(Tick(tick - span.range.start)),
        )),
    }
}

/// Biến đổi thế giới của socket `socket` trên một đạo cụ tại `tick`: biến đổi của đạo cụ ghép với
/// socket trong hệ đạo cụ, có tính góc bản lề của bộ phận quay mang socket đó
/// ([`crate::model::Prop::socket_local_at`]). Đây là đích mà tay phải bám khi có tiếp xúc tới
/// socket này. `None` trong cùng các trường hợp của [`prop_transform`], hoặc khi socket không có.
pub fn prop_socket_transform(
    take: &Take,
    lib: &Library,
    socket: &SocketRef,
    tick: Tick,
) -> Option<Transform> {
    let track = take.prop(&socket.owner)?;
    let local = lib
        .prop_of(take, &socket.owner)?
        .socket_local_at(&socket.socket, &track.hinge_angles_at(tick))?;
    Some(prop_transform(take, Some(lib), &socket.owner, tick)?.compose(&local))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{Fps, TickRange};
    use crate::fixture::world::{build_world, DiagramMap, LabWorld};
    use crate::ids::SocketRef;
    use crate::model::{PropDriverSpan, PropTrack, RestFace};

    fn world() -> LabWorld {
        build_world(&crate::fixture::transfer(), &DiagramMap::declared()).unwrap()
    }

    fn frames(a: i64, b: i64) -> TickRange {
        TickRange::from_frames(Fps::F24, a, b)
    }

    #[test]
    fn curve_driver_is_sampled_at_the_tick() {
        let w = world();
        let lib = w.library();
        for frame in [0, 36, 47, 48, 95] {
            let tick = Fps::F24.frame_to_tick(frame);
            let got = prop_transform(&w.take, Some(&lib), "box", tick).unwrap();
            assert_eq!(Some(got), w.prop_transform(frame), "khung {frame}");
        }
        // Ngoài take không nguồn nào phủ; đạo cụ lạ không có.
        assert!(prop_transform(&w.take, None, "box", Fps::F24.frame_to_tick(96)).is_none());
        assert!(prop_transform(&w.take, None, "crate", Tick(0)).is_none());
    }

    #[test]
    fn surface_and_free_drivers() {
        let w = world();
        let mut take = w.take.clone();
        let mut lib = w.library();
        // Hộp nằm trên sàn tới khung 24, rồi rơi tự do.
        let rest = Transform::from_translation(Vec3::new(0.2, 0.0, 0.095));
        take.props[0].drivers = vec![
            PropDriverSpan {
                range: frames(0, 24),
                driver: PropDriver::Surface {
                    surface: SurfaceRef {
                        owner: None,
                        surface: "floor".into(),
                    },
                    offset: rest,
                },
            },
            PropDriverSpan {
                range: frames(24, 96),
                driver: PropDriver::Free {
                    start: rest,
                    velocity: Vec3::new(1.0, 0.0, 2.0),
                    angular_velocity: Vec3::new(0.0, 0.0, std::f64::consts::PI),
                    gravity: Vec3::new(0.0, 0.0, -10.0),
                },
            },
        ];
        let at = |take: &Take, lib: &Library, id: &str, f: i64| {
            prop_transform(take, Some(lib), id, Fps::F24.frame_to_tick(f))
        };
        assert_eq!(at(&take, &lib, "box", 10), Some(rest));
        // Gốc thời gian của quỹ đạo tự do là đầu khoảng nguồn: khung 24 đúng bằng `start`.
        assert_eq!(at(&take, &lib, "box", 24), Some(rest));
        // Sau 0,5 giây: x = 0,2 + 0,5; z = 0,095 + 1 − 1,25; xoay nửa vòng × 0,5 = 90° quanh Z.
        let half = at(&take, &lib, "box", 36).unwrap();
        assert!(half.translation.distance(Vec3::new(0.7, 0.0, -0.155)) < 1e-12);
        assert!(half.rotation.rotate(Vec3::X).distance(Vec3::Y) < 1e-12);

        // Hộp thứ hai tựa lên mặt `top` của hộp thứ nhất và đi theo nó.
        lib.props[0].rest_faces.push(RestFace {
            id: "top".into(),
            frame: Transform::from_translation(Vec3::new(0.0, 0.0, 0.095)),
            half_extents: [0.1, 0.1],
        });
        take.props.push(PropTrack {
            id: "book".into(),
            prop: lib.props[0].doc_ref(),
            drivers: vec![PropDriverSpan {
                range: frames(0, 96),
                driver: PropDriver::Surface {
                    surface: SurfaceRef {
                        owner: Some("box".into()),
                        surface: "top".into(),
                    },
                    offset: Transform::from_translation(Vec3::new(0.0, 0.0, 0.02)),
                },
            }],
            hinges: Vec::new(),
        });
        let book = at(&take, &lib, "book", 10).unwrap();
        assert!(book.translation.distance(Vec3::new(0.2, 0.0, 0.21)) < 1e-12);
        // Thiếu thư viện thì không biết mặt tựa của đạo cụ.
        assert!(prop_transform(&take, None, "book", Tick(0)).is_none());
        let stage = SurfaceRef {
            owner: None,
            surface: "floor".into(),
        };
        assert_eq!(surface_frame(&take, None, &stage, Tick(0)), Some(Transform::IDENTITY));

        // Vòng mặt đỡ (hộp tựa lên sách, sách tựa lên hộp) không lặp vô hạn.
        take.props[0].drivers = vec![PropDriverSpan {
            range: frames(0, 96),
            driver: PropDriver::Surface {
                surface: SurfaceRef {
                    owner: Some("book".into()),
                    surface: "top".into(),
                },
                offset: Transform::IDENTITY,
            },
        }];
        assert!(at(&take, &lib, "box", 10).is_none());
        assert!(at(&take, &lib, "book", 10).is_none());

        // Tay dẫn cần bộ giải.
        take.props[0].drivers = vec![PropDriverSpan {
            range: frames(0, 96),
            driver: PropDriver::Hand {
                socket: SocketRef::new("lan", "grip.R"),
                grip: "left".into(),
            },
        }];
        assert!(at(&take, &lib, "box", 10).is_none());
    }
}
