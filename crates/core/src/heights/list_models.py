"""Writes models.txt, the list of national geoid models that Geotiffy can download.

Which models, and what they are called, is decided here. What each one leads from and to, where it is meant for and how
good it is comes from PROJ's database, and its size and checksum from the list of PROJ's server:

    curl -o files.geojson https://cdn.proj.org/files.geojson
    python list_models.py files.geojson <target>/.../proj/build/data/proj.db > models.txt

Take the database that our build of PROJ made. The licences are in the README of each agency's folder in OSGeo/PROJ-data.
"""

import json
import sqlite3
import sys

BY = "CC BY 4.0"
OPEN = "Licence Ouverte 2.0"
US = ("NOAA, National Geodetic Survey", "public domain")
CA = ("Natural Resources Canada", "Open Government Licence - Canada")
AU = ("Geoscience Australia", BY)
NZ = ("Land Information New Zealand", BY)
FR = ("IGN France", OPEN)
GB = ("Ordnance Survey", "BSD 2-Clause")
ES = ("IGN España, www.ign.es", BY)
DK = ("Klimadatastyrelsen", BY)
NO = ("Kartverket", BY)
PL = ("Główny Urząd Geodezji i Kartografii", BY)
JP = ("Geospatial Information Authority of Japan", BY)

# The file, its name, the systems it leads from and to where it serves several, and whose it is. The first of those that
# lead to the same heights is offered first.
MODELS = [
    ("us_noaa_g2018u0", "GEOID18", 6319, [5703], US),
    ("us_noaa_g2012bu0", "GEOID12B", 6319, [5703], US),
    ("us_noaa_g2012ba0", "GEOID12B", 6319, [5703], US),
    ("us_noaa_g2018p0", "GEOID18", 6319, [6641, 6642], US),
    ("us_noaa_g2012bg0", "GEOID12B", 6324, [6644, 6640], US),
    ("us_noaa_g2012bs0", "GEOID12B", 6321, [6643], US),
    ("ca_nrc_CGG2013an83", "CGG2013a", 10413, [9245], CA),
    ("ca_nrc_HT2_2010v70", "HTv2.0", 10413, [5713], CA),
    ("mx_inegi_ggm10", "GGM10", 6364, [5703], ("INEGI", BY)),
    ("co_igac_QGeoidCOL2023", "QGeoidCOL2023", 20045, [11513], ("Instituto Geográfico Agustín Codazzi", BY)),
    ("ar_ign_GEOIDE-Ar16", "GEOIDE-Ar16", 5342, [9255], ("Instituto Geográfico Nacional, Argentina", BY)),
    ("au_ga_AUSGeoid2020_20180201", "AUSGeoid2020", 7843, [5711], AU),
    ("au_ga_AUSGeoid09_V1.01", "AUSGeoid09", 4939, [5711, 5712], AU),
    ("nz_linz_nzgeoid2016", "NZGeoid2016", 4959, [7839], NZ),
    ("nz_linz_nzgeoid2009", "NZGeoid2009", 4959, [4440], NZ),
    ("nc_dittt_RANC15", "RANC15", 10311, [9351], ("DITTT, New Caledonia", OPEN)),
    ("jp_gsi_jpgeo2024", "JPGEO2024", 6667, [11317], JP),
    ("jp_gsi_gsigeo2011", "GSIGEO2011", 6667, [6695], JP),
    ("za_cdngi_sageoid2010", "SAGEOID2010", 7910, [9279], ("CD:NGI, South Africa", BY)),
    ("uk_os_OSGM15_GB", "OSGM15", 11008, [5701, 5740, 5742, 5746, 5749, 5750], GB),
    ("uk_os_OSGM15_Belfast", "OSGM15", 4943, [5732], GB),
    ("uk_os_OSGM15_Malin", "OSGM15", 4943, [5731], GB),
    ("de_bkg_gcg2016", "GCG2016", 10283, [7837], ("Bundesamt für Kartographie und Geodäsie", BY)),
    ("fr_ign_RAF20", "RAF20", 9781, [5720], FR),
    ("fr_ign_RAC23", "RAC23", 9781, [5721], FR),
    ("fr_ign_RAGTBT2016", "RAGTBT2016", 5488, [5757], FR),
    ("fr_ign_RAMART2016", "RAMART2016", 5488, [5756], FR),
    ("fr_ign_RAR07_bl", "RAR07", 4971, [5758], FR),
    ("fr_ign_ggguy15", "GGGUY15", 4967, [5755], FR),
    ("fr_ign_ggm23v2", "GGM23", 10670, [11157], FR),
    ("es_ign_egm08-rednap", "EGM08-REDNAP", 11130, [5782, 9392, 9393, 9394, 10352, 9402, 10354], ES),
    ("es_ign_egm08-rednap-canarias", "EGM08-REDNAP", 4080, [9395, 9396, 9397, 9398, 9399, 9400, 9401], ES),
    ("pt_dgt_GeodPT08", "GeodPT08", 11107, [5780], ("Direção-Geral do Território", BY)),
    ("be_ign_hBG18", "hBG18", 11214, [5710], ("C. Slobbe and others, doi.org/10.5880/isg.2018.003", BY)),
    ("nl_nsgi_nlgeo2018", "NLGEO2018", 11036, [5709], ("NSGI", BY)),
    ("ch_swisstopo_chgeo2004_ETRS89_LN02", "CHGeo2004", 4937, [5728], ("swisstopo", "CC0")),
    ("ch_swisstopo_chgeo2004_ETRS89_LHN95", "CHGeo2004", 4937, [5729], ("swisstopo", "CC0")),
    ("at_bev_GEOID_GRS80_Oesterreich", "Geoid Österreich", 11056, [9274], ("BEV, Austria", BY)),
    ("cz_cuzk_CR-2005", "CR-2005", 11069, [8357], ("ČÚZK", BY)),
    ("sk_gku_Slovakia_ETRS89h_to_Baltic1957", "DVRM05", 11075, [8357], ("GKÚ Bratislava", BY)),
    ("pl_gugik_geoid2021-PL-EVRF2007-NH", "geoid2021", 9701, [9651], PL),
    ("pl_gugik_geoid2011-PL-KRON86-NH", "geoid2011", 9701, [9650], PL),
    ("hu_bme_geoid2014", "geoid2014", 11162, [5787], ("BME, Hungary", "CC BY-SA 4.0")),
    ("si_gurs_SLO-VRP2016-Koper", "SLO-VRP2016", 4883, [8690], ("Geodetska uprava Republike Slovenije", BY)),
    ("lv_lgia_lv14", "LV'14", 4949, [7700], ("LGIA, Latvia", BY)),
    ("fi_nls_fin2023n2000", "FIN2023N2000", 10689, [3900], ("National Land Survey of Finland", BY)),
    ("se_lantmateriet_SWEN17_RH2000", "SWEN17", 4977, [5613], ("Lantmäteriet", "CC0")),
    ("no_kv_HREF2025A_NN2000_EUREF89", "HREF2025A", 10874, [11394], NO),
    ("no_kv_HREF2018B_NN2000_EUREF89", "HREF2018B", 10874, [5941], NO),
    ("no_kv_Svalbard_EUREF89_SVD2024", "SVD2024", 10874, [10999], NO),
    ("dk_sdfi_dvr90_2023", "DVR90(2023)", 4937, [10485], DK),
    ("dk_sdfe_fvr09", "FVR09", 11086, [5317], DK),
    ("dk_sdfe_gvr2016", "GVR2016", 4909, [8267], DK),
    ("is_lmi_Icegeoid_ISN2016", "Icegeoid", 8085, [8089], ("Landmælingar Íslands", BY)),
]

# Where PROJ's database names no area with the conversion: that of the heights is taken.
OPERATION = """
select t.auth_name, t.code, t.accuracy from grid_transformation t
join grid_alternatives a on a.original_grid_name = t.grid_name
where a.proj_grid_name = ? and t.source_crs_code = ? and t.target_crs_code = ? and t.deprecated = 0
order by t.accuracy is null, t.accuracy
"""
EXTENT = """
select e.name, e.west_lon, e.south_lat, e.east_lon, e.north_lat from usage u
join extent e on e.auth_name = u.extent_auth_name and e.code = u.extent_code
where u.object_table_name = ? and u.object_auth_name = ? and u.object_code = ?
"""


def main(files: str, database: str) -> None:
    with open(files, encoding="utf-8") as file:
        published = {it["properties"].get("name"): it["properties"] for it in json.load(file)["features"]}
    proj = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    print("# Written by list_models.py. File, name, from, to, accuracy in metres, west, south, east, north, area,")
    print("# bytes, SHA-256, owner, licence.")
    for stem, name, source, targets, (owner, licence) in MODELS:
        entry = published[f"{stem}.tif"]
        for target in targets:
            found = proj.execute(OPERATION, (f"{stem}.tif", str(source), str(target))).fetchone()
            if found is None:
                sys.exit(f"PROJ knows no way from {source} to {target} with {stem}")
            authority, code, accuracy = found
            extent = proj.execute(EXTENT, ("grid_transformation", authority, code)).fetchone()
            extent = extent or proj.execute(EXTENT, ("vertical_crs", "EPSG", str(target))).fetchone()
            area, *box = extent
            # 998 and 999 say that nobody knows.
            known = "-" if accuracy is None or accuracy > 100 else accuracy
            row = [f"{stem}.tif", name, source, target, known, *box, area]
            row += [entry["file_size"], entry["sha256sum"], owner, licence]
            print("\t".join(str(it) for it in row))


sys.stdout.reconfigure(encoding="utf-8", newline="\n")
main(*sys.argv[1:])
