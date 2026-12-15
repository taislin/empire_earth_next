//! The right drag shared by the Units tab and the game view. Keep the original
//! screen point for command picking and the press's world height for projection.
use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeRectangle};
use ee_base::math::um::{lrintf, um_arctan2};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Gesture {
    pub slot: Option<u32>,
    pub rect: GeRectangle,
    pub down: Ge2DPoint,
    pub point: Ge3DPoint,
    pub active: bool,
    pub can_face: bool,
    pub facing: Option<f32>,
    #[cfg(not(test))]
    arrow: Option<std::sync::Arc<crate::screens::cu_direct::Arrow>>,
}

impl Gesture {
    pub fn new(
        slot: u32,
        view: GeRectangle,
        _camera: &std::sync::Arc<ee_sim::world::camera_targets::CameraTargets>,
    ) -> Self {
        let rect = GeRectangle::new(view.left, view.top, view.left + 1.0, view.top + 1.0);
        Self {
            slot: Some(slot),
            rect,
            #[cfg(not(test))]
            arrow: Some(std::sync::Arc::new(crate::screens::cu_direct::Arrow::new(_camera.clone()))),
            ..Self::default()
        }
    }

    pub fn begin(&mut self, at: Ge2DPoint, point: Ge3DPoint, can_face: bool) {
        let down = Ge2DPoint { x: lrintf(at.x) as f32, y: lrintf(at.y) as f32 };
        self.point = point;
        self.down = down;
        self.rect = GeRectangle::new(down.x, down.y, down.x, down.y);
        self.active = true;
        self.can_face = can_face;
        self.facing = None;
    }

    pub fn update(&mut self, at: Ge2DPoint, target: Ge3DPoint, width: f32) -> Option<f32> {
        let threshold = width * super::DRAG_FRACTION;
        if self.active
            && self.can_face
            && (self.facing.is_some() || threshold * threshold < at.distance_to_squared(self.down))
        {
            self.facing = Some(um_arctan2(-(target.x - self.point.x), target.y - self.point.y));
        }
        self.facing
    }

    /// A plain right click faces along the vector from group centre to the original world point.
    pub fn group_facing(&self, centre: Ge2DPoint) -> f32 {
        um_arctan2(-(self.point.x - centre.x), self.point.y - centre.y)
    }

    pub fn cancel(&mut self) {
        self.active = false;
        self.facing = None;
    }

    #[cfg(not(test))]
    pub fn projected_target(&self, at: Ge2DPoint) -> Option<Ge3DPoint> {
        self.arrow.as_ref().map(|a| a.project(at, self.point.z))
    }

    #[cfg(not(test))]
    pub fn draw(&self) {
        if let (Some(angle), Some(arrow)) = (self.facing, &self.arrow) {
            arrow.draw(angle, self.point);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_latches_only_past_two_percent_and_resets_after_release() {
        let mut g = Gesture::new(73, GeRectangle::new(0.0, 25.0, 900.0, 600.0), &Default::default());
        let down = Ge2DPoint { x: 0.8, y: 33.2 };
        let origin = Ge3DPoint { x: 2., y: 3., z: 4. };
        let target = Ge3DPoint { x: 1., y: 3., z: 9. };
        g.begin(down, origin, true);
        let from_right = g.group_facing(Ge2DPoint { x: 3., y: 3. });
        assert!((from_right - std::f32::consts::FRAC_PI_2).abs() < 0.001);
        assert_eq!(g.facing, None, "a plain group-facing order is not a drag");
        assert_eq!(g.down, Ge2DPoint { x: 1., y: 33. });
        assert_eq!(g.update(Ge2DPoint { x: 21., y: 33. }, target, 1000.), None);
        let angle = g.update(Ge2DPoint { x: 22., y: 33. }, target, 1000.).unwrap();
        assert!((angle - std::f32::consts::FRAC_PI_2).abs() < 0.001);
        assert_eq!(g.update(down, target, 1000.), Some(angle));
        g.cancel();
        assert!(!g.active);
        assert_eq!(g.update(Ge2DPoint { x: 22., y: 33. }, target, 1000.), None);
        g.begin(down, origin, false);
        assert_eq!(g.update(Ge2DPoint { x: 22., y: 33. }, target, 1000.), None);
    }
}
