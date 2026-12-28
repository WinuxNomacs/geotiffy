//! DJI's numbers for its drones and cameras, from the table of webodm-dji-mission-planner: from DJI's documentation of WPML and
//! its page of supported products, and for the Matrice 4E and 4T from missions that DJI Pilot 2 wrote. The drones of DJI Fly are
//! left out: nearly all of them are said to share the number 68.

/// The drone of a number and a variant.
pub(crate) fn drone(number: u32, variant: u32) -> Option<&'static str> {
    Some(match (number, variant) {
        (60, _) => "Matrice 300 RTK",
        (67, 0) => "Matrice 30",
        (67, 1) => "Matrice 30T",
        (77, 0) => "Mavic 3E",
        (77, 1) => "Mavic 3T",
        (77, 2) => "Mavic 3M",
        (89, _) => "Matrice 350 RTK",
        (91, 0) => "Matrice 3D",
        (91, 1) => "Matrice 3TD",
        (99, 0) => "Matrice 4E",
        (99, 1) => "Matrice 4T",
        (100, 0) => "Matrice 4D",
        (100, 1) => "Matrice 4TD",
        _ => return None,
    })
}

/// The camera of a number.
pub(crate) fn camera(number: u32) -> Option<&'static str> {
    Some(match number {
        42 => "Zenmuse H20",
        43 => "Zenmuse H20T",
        61 => "Zenmuse H20N",
        82 => "Zenmuse H30",
        83 => "Zenmuse H30T",
        52 => "Matrice 30",
        53 => "Matrice 30T",
        66 => "Mavic 3E",
        67 => "Mavic 3T",
        68 => "Mavic 3M",
        80 => "Matrice 3D",
        81 => "Matrice 3TD",
        88 => "Matrice 4E",
        89 => "Matrice 4T",
        98 => "Matrice 4D",
        99 => "Matrice 4TD",
        _ => return None,
    })
}
