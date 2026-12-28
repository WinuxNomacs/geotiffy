//! Says what missions hold, without any of their places: `cargo run --example show -- mission.kmz ...`

fn main() {
    for path in std::env::args_os().skip(1) {
        println!("{}", std::path::Path::new(&path).display());
        let mission = match dji_mission::Mission::open(&path) {
            Ok(mission) => mission,
            Err(error) => {
                println!("  {error}");
                continue;
            }
        };
        let drone = mission.drone.map(|it| {
            it.name()
                .map_or(format!("number {}", it.number), str::to_owned)
        });
        let camera = mission.camera.map(|it| {
            it.name()
                .map_or(format!("number {}", it.number), str::to_owned)
        });
        println!(
            "  drone {drone:?}, camera {camera:?}, takeoff height {:?}",
            mission.takeoff.map(|it| it.height)
        );
        if let Some(plan) = &mission.plan {
            println!(
                "  plan {}, area of {} corners, line of {}, overlaps {:?} and {:?}",
                plan.kind,
                plan.area.len(),
                plan.line.len(),
                plan.overlap_along,
                plan.overlap_across,
            );
        }
        for route in &mission.routes {
            let heights = route.waypoints.iter().filter_map(|it| it.height);
            let (low, high) = heights
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), height| {
                    (low.min(height), high.max(height))
                });
            println!(
                "  route {:?}: {} waypoints at {low:.2} to {high:.2} m from {}, {:?} m/s, photos {:?}",
                route.number,
                route.waypoints.len(),
                route.heights,
                route.speed,
                route.photos,
            );
        }
    }
}
