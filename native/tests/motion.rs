#[path = "../src/ui/physics.rs"]
mod physics;
use physics::*;

#[test]
fn spring_converges_at_different_refresh_rates() {
    let mut samples = Vec::new();
    for hz in [60, 90, 120] {
        let mut s = Spring::new(0., 0.);
        for i in 1..=hz {
            let active = s.update(1., i as f64 / hz as f64, 480., 36., true);
            if i == hz / 10 {
                samples.push(s.x);
            }
            if i == hz {
                assert!(!active);
            }
        }
        assert_eq!(s.x, 1.);
    }
    assert!(samples.iter().all(|x| (x - samples[0]).abs() < 0.01));
}

#[test]
fn interruption_preserves_position_and_reduced_motion_snaps() {
    let mut s = Spring::new(0., 0.);
    s.update(1., 0.05, 480., 36., true);
    let before = s.x;
    assert!(before > 0. && before < 1.);
    s.update(0., 0.05, 480., 36., true);
    assert_eq!(s.x, before);
    s.update(0., 0.051, 480., 36., true);
    assert!(s.x > before);
    s.update(0., 6., 480., 36., true);
    assert!(s.x.is_finite());
    assert!(!s.update(1., 6., 480., 36., false));
    assert_eq!(s.x, 1.);
}

#[test]
fn easing_respects_endpoints_and_keyframes() {
    for f in [material, ease_out, smooth] {
        assert_eq!(f(0.), 0.);
        assert_eq!(f(1.), 1.);
        assert!((1..=100).all(|i| f(i as f32 / 100.) >= f((i - 1) as f32 / 100.)));
    }
    let points = [(0., 0.), (0.5, 1.25), (1., 1.)];
    assert_eq!(keyframes(0.5, &points), 1.25);
    assert_eq!(keyframes(2., &points), 1.);
}

#[test]
fn tween_keeps_its_clock_and_reverses_from_the_current_value() {
    let mut t = Tween::new(0., 0.);
    assert_eq!(t.sample(1., 0., 1.), 0.);
    assert_eq!(t.sample(1., 0.25, 1.), 0.25);
    assert_eq!(t.sample(0., 0.5, 1.), 0.5);
    assert_eq!(t.sample(0., 1., 1.), 0.25);
    assert_eq!(t.sample(1., 1., 0.), 1.);
    assert_eq!(t.sample(1., 2., 0.15), 1.);
}
