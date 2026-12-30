use super::*;

#[derive(Default, Clone, Copy)]
struct Track {
    start: Pos2,
    last: Pos2,
    velocity: Vec2,
    vertical: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Swipe {
    pub offset: f32,
    pub end: Option<f32>,
}

/// Observe only a horizontal gesture that began in this region. Vertical
/// motion stays with egui's kinetic scroll area, including its touch fling.
pub(super) fn swipe(ui: &Ui, id: Id, region: Rect) -> Swipe {
    let (start, end, down, pos, velocity) = ui.input(|i| {
        let p = &i.pointer;
        (
            p.any_pressed(),
            p.any_released(),
            p.any_down(),
            p.interact_pos(),
            p.velocity(),
        )
    });
    if !start && !end && !down {
        return Swipe::default();
    }
    let mut track = ui.data(|d| d.get_temp::<Track>(id));
    if start {
        track = pos
            .filter(|p| region.contains(*p) && ui.clip_rect().contains(*p))
            .map(|p| Track {
                start: p,
                last: p,
                ..Default::default()
            });
    }
    let mut swipe = Swipe::default();
    if let Some(mut t) = track {
        if let Some(p) = pos {
            t.last = p;
            if !end {
                t.velocity = velocity;
            }
        }
        let delta = t.last - t.start;
        t.vertical |= delta.y.abs() > 8. && delta.y.abs() > delta.x.abs();
        if !t.vertical && delta.x.abs() > 8. && delta.x.abs() > 1.25 * delta.y.abs() {
            swipe.offset = delta.x;
            if end {
                let predicted = delta.x + t.velocity.x.clamp(-1600., 1600.) * 0.095;
                if predicted.abs() > region.width().min(340.) * 0.23 && delta.x.abs() > 20. {
                    swipe.end = Some(predicted);
                }
            }
        }
        track = (down && !end).then_some(t);
    }
    ui.data_mut(|d| {
        if let Some(t) = track {
            d.insert_temp(id, t);
        } else {
            d.remove::<Track>(id);
        }
    });
    swipe
}
