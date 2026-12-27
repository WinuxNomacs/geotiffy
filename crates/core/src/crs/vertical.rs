//! The part of a coordinate system that heights are counted in, and the way from its ellipsoid to that of another.

use std::ffi::CStr;
use std::ptr;

use gdal::spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef};
use serde_json::{Value, json};

use super::Crs;
use crate::error::{Error, Result, printable};

/// The systems for heights above NAVD88 in feet, which the register has beside that in metres.
const NAVD88: u32 = 5703;
const NAVD88_IN_US_FEET: u32 = 6360;
const NAVD88_IN_FEET: u32 = 8228;

/// The feet that heights are in: their names, how many metres they are, and their codes in the EPSG register.
const FEET: [(&str, f64, i32); 2] = [
    ("foot", 0.3048, 9002),
    ("US survey foot", 1200.0 / 3937.0, 9003),
];

impl Crs {
    fn parts(&self) -> Option<Value> {
        let mut system: Value = serde_json::from_str(self.definition.as_deref()?).ok()?;
        // One with a change to another system.
        while let Some(source) = system.get_mut("source_crs") {
            system = source.take();
        }
        Some(system)
    }

    /// What its heights are counted from, when that is not the ellipsoid: the name of the datum, which several systems can
    /// share, such as one in metres and one in feet. For a system of heights alone, that of itself.
    pub(crate) fn vertical_datum(&self) -> Option<String> {
        fn of(system: &Value) -> Option<String> {
            if system["type"] == "VerticalCRS" {
                return datum_name(system);
            }
            system["components"].as_array()?.iter().find_map(of)
        }
        of(&self.parts()?)
    }

    /// The name of the datum that its places are counted from, such as `World Geodetic System 1984`.
    pub(crate) fn datum(&self) -> Option<String> {
        fn of(system: &Value) -> Option<String> {
            datum_name(system)
                .or_else(|| of(system.get("base_crs")?))
                .or_else(|| of(system["components"].as_array()?.first()?))
        }
        of(&self.parts()?)
    }

    /// The same without what heights are counted from.
    pub(crate) fn without_heights(&self) -> Result<Crs> {
        let parts = self.parts();
        let first = parts.as_ref().and_then(|it| it["components"].get(0));
        let flat = match first {
            Some(first) => Crs::from_projjson(&first.to_string())?,
            None => self.clone(),
        };
        let reference = flat.reference()?;
        // SAFETY: the handle outlives the call, and null keeps the name.
        let changed = unsafe { gdal_sys::OSRDemoteTo2D(reference.to_c_hsrs(), ptr::null()) };
        match changed {
            gdal_sys::OGRErr::OGRERR_NONE => Ok(Crs::of(&reference)),
            _ => Err(self.no_other_heights()),
        }
    }

    fn no_other_heights(&self) -> Error {
        Error::new(format!(
            "the coordinate system {} cannot be given other heights",
            self.name
        ))
    }

    /// The same with heights above its own ellipsoid. `None` for a system from before satellites, whose ellipsoid is not the
    /// one that receivers count from.
    pub(crate) fn above_ellipsoid(&self) -> Result<Option<Crs>> {
        let flat = self.without_heights()?;
        if !is_of_satellites(&flat.reference()?) {
            return Ok(None);
        }
        let reference = flat.reference()?;
        // SAFETY: the handle outlives the call, and null keeps the name.
        let changed = unsafe { gdal_sys::OSRPromoteTo3D(reference.to_c_hsrs(), ptr::null()) };
        match changed {
            gdal_sys::OGRErr::OGRERR_NONE => Ok(Some(Crs::of(&reference))),
            _ => Err(self.no_other_heights()),
        }
    }

    /// What to say when [`Crs::above_ellipsoid`] gives none.
    pub(crate) fn names_no_ellipsoid(&self) -> String {
        format!(
            "{} cannot name heights above the ellipsoid, so the result does not say what its heights count from",
            self.name
        )
    }

    /// The same with the heights that have this EPSG code, in units of this many metres.
    pub(crate) fn with_heights(&self, code: u32, metres: f64) -> Result<Crs> {
        let is = |unit: f64| (metres / unit - 1.0).abs() < 1e-7;
        let code = match code {
            NAVD88 if is(1200.0 / 3937.0) => NAVD88_IN_US_FEET,
            NAVD88 if is(0.3048) => NAVD88_IN_FEET,
            other => other,
        };
        let part = |crs: &Crs| crs.parts().ok_or_else(|| self.no_other_heights());
        let flat = self.without_heights()?;
        let heights = Crs::from_epsg(code)?;
        let mut vertical = part(&heights)?;
        let axis = &mut vertical["coordinate_system"]["axis"][0];
        let own = match &axis["unit"] {
            Value::String(_) => 1.0,
            unit => unit["conversion_factor"].as_f64().unwrap_or(1.0),
        };
        if !is(own) {
            let foot = FEET.iter().find(|it| is(it.1));
            axis["unit"] = match is(1.0) {
                true => json!("metre"),
                false => json!({
                    "type": "LinearUnit",
                    "name": foot.map_or("unknown", |it| it.0),
                    "conversion_factor": metres,
                }),
            };
            // It is no longer the one in the register.
            if let Some(vertical) = vertical.as_object_mut() {
                vertical.remove("id");
            }
        }
        let both = json!({
            "type": "CompoundCRS",
            "name": format!("{} + {}", flat.name, heights.name),
            "components": [part(&flat)?, vertical],
        });
        Crs::from_projjson(&both.to_string())
    }
}

impl Crs {
    /// For a file. GeoTIFF names a unit of heights by its code, which PROJ leaves out of a definition: without it GDAL writes
    /// an unknown unit, and reads that as the metre.
    pub(crate) fn to_write(&self) -> Result<SpatialRef> {
        const UNIT: &CStr = c"COMPD_CS|VERT_CS|UNIT";
        let reference = self.reference()?;
        if !reference.is_compound() {
            return Ok(reference);
        }
        // SAFETY: the handle and the texts outlive the calls, which take no name of the unit when there is no place for it.
        unsafe {
            let handle = reference.to_c_hsrs();
            let own = c"COMPD_CS|VERT_CS";
            let is_registered = !gdal_sys::OSRGetAuthorityCode(handle, own.as_ptr()).is_null();
            let metres =
                gdal_sys::OSRGetTargetLinearUnits(handle, c"VERT_CS".as_ptr(), ptr::null_mut());
            let known = FEET.iter().find(|it| (metres / it.1 - 1.0).abs() < 1e-7);
            if let Some((_, _, code)) = known
                && !is_registered
            {
                gdal_sys::OSRSetAuthority(handle, UNIT.as_ptr(), c"EPSG".as_ptr(), *code);
            }
        }
        Ok(reference)
    }
}

fn datum_name(system: &Value) -> Option<String> {
    let datum = system
        .get("datum")
        .or_else(|| system.get("datum_ensemble"))?;
    Some(printable(datum["name"].as_str()?))
}

/// Whether its ellipsoid is GRS 80 or that of WGS 84, which are the same to 0.1 mm: those of the systems for satellites.
fn is_of_satellites(reference: &SpatialRef) -> bool {
    let mut error = gdal_sys::OGRErr::OGRERR_NONE;
    // SAFETY: the handle and the place for the error outlive the calls.
    let (radius, flattening) = unsafe {
        (
            gdal_sys::OSRGetSemiMajor(reference.to_c_hsrs(), &mut error),
            gdal_sys::OSRGetInvFlattening(reference.to_c_hsrs(), &mut error),
        )
    };
    error == gdal_sys::OGRErr::OGRERR_NONE
        && (radius - 6_378_137.0).abs() < 0.01
        && (flattening - 298.2572).abs() < 0.001
}

/// Takes places from a system to longitude, latitude and height in the geographic system of a geoid model.
pub(crate) struct ToEllipsoid(CoordTransform);

// SAFETY: as for `Conversion`.
unsafe impl Send for ToEllipsoid {}

impl ToEllipsoid {
    pub(crate) fn new(from: &Crs, to: u32) -> Result<ToEllipsoid> {
        let to = Crs::from_epsg(to)?;
        // Without heights for a system from before satellites, so that PROJ leaves them alone.
        let (from, to) = match from.above_ellipsoid()? {
            Some(from) => (from, to),
            None => (from.without_heights()?, to.without_heights()?),
        };
        let (mut from, mut to) = (from.reference()?, to.reference()?);
        for reference in [&mut from, &mut to] {
            reference.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        }
        Ok(ToEllipsoid(CoordTransform::new(&from, &to)?))
    }

    /// Longitude, latitude, and how far the ellipsoid of the places lies above the other one in metres. Not a number where
    /// there is no way.
    pub(crate) fn convert(&self, places: &[(f64, f64)]) -> Vec<(f64, f64, f64)> {
        let (mut xs, mut ys): (Vec<f64>, Vec<f64>) = places.iter().copied().unzip();
        let mut zs = vec![0.0; places.len()];
        // It fails as a whole when any point fails, and converts the others all the same.
        let _ = self.0.transform_coords(&mut xs, &mut ys, &mut zs);
        (xs.into_iter().zip(ys).zip(zs))
            .map(
                |((x, y), z)| match x.is_finite() && y.is_finite() && z.is_finite() {
                    true => (x, y, z),
                    false => (f64::NAN, f64::NAN, f64::NAN),
                },
            )
            .collect()
    }
}
