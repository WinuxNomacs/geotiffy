# dji-mission

Reads the missions of DJI's drones in Rust: the KMZ files with WPML that DJI Pilot 2 and FlightHub 2 write. It needs no
other program and no C library.

```rust,no_run
let mission = dji_mission::Mission::open("survey.kmz")?;
for route in &mission.routes {
    println!("{} waypoints, heights from {}", route.waypoints.len(), route.heights);
}
# Ok::<(), dji_mission::Error>(())
```

- **What the heights count from is never guessed.** Each route says it: from the ellipsoid, the takeoff point or the ground. These
  can differ by tens of metres and more. A way that the package does not know is given back by its name.
- **The planned takeoff point is only for reference.** The drone counts from where it really takes off. In some files the height of
  this point is wrong, such as 0: it is given only where the file has the field that comes with a real one.
- **It only reads.** A mission file comes from elsewhere, so sizes are bounded, and a damaged file is an error.

It was made for [Geotiffy](https://github.com/WinuxNomacs/geotiffy), and builds on what was learnt with
[webodm-dji-mission-planner](https://github.com/WinuxNomacs/webodm-dji-mission-planner). It is not a product of DJI.

Licensed under MIT or Apache-2.0, as you choose.
