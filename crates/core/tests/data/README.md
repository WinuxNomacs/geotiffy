# Test data

Small pieces of real files, for what generated ones don't show, and files made elsewhere. The only real rasters in this
repo are those of aukerman: see the test data rule in [CLAUDE.md](../../../../CLAUDE.md).

## aukerman

Three 512 x 512 pixel pieces (about 26 x 26 m) of one drone survey: `orthophoto.tif` (red, green, blue and opacity),
`dsm.tif` (heights of the surface, trees included) and `dtm.tif` (heights of the ground). They show trees, a road and a
corner without data.

Their grids do not match, as delivered by WebODM: the DSM and DTM are offset by a part of a pixel, and the orthophoto's
pixels are slightly smaller.

- **Source:** the [Aukerman dataset](https://github.com/OpenDroneMap/odm_data_aukerman) of OpenDroneMap, released
  under CC0-1.0: aerial photos of a public park, taken in 2016.
- **Made** on 2026-12-12 by processing the photos in WebODM (ODX 3.8.7) with the DSM and DTM options on, then cutting
  the same area out of each result with rasterio 1.5.2. The pixels are unchanged; overviews were left out.

## decoded

Small synthetic files, made by `decoded/make.py` on 2026-12-26 with rasterio 1.5.2, imagecodecs 2026.11.11 and tifffile
2026.12.12: nothing here can write JPEG 2000 or JPEG XL. Every pixel follows from a formula that the tests know too, and
where they lie is made up.
