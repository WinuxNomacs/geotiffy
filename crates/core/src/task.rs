//! Computing a new file from the values of others.

use std::path::{Path, PathBuf};

use crate::around::{Neighbourhood, Statistic};
use crate::buildings::buildings;
use crate::colouring::Colouring;
use crate::compute::{Computed, Marking, Work, WorkRule, check_rows};
use crate::convert::{
    Compression, ConvertOptions, Fit, Outlook, Plan, Resampling, about_making,
    check_can_be_computed, check_is_one_image, check_pixel_size, check_storing, kept, moved,
    store_again, write_new,
};
use crate::crs::Conversion;
use crate::error::{Error, Result};
use crate::formula::{Formula, Named};
use crate::ground::{GroundFilter, Judging, Provisional};
use crate::identify::number_text;
use crate::job::OnProgress;
use crate::made_by::{Setting as Said, name_of};
use crate::numbers::Numbers;
use crate::patches::Patches;
use crate::placed::Affine;
use crate::raster::{BandInfo, Raster, check_block_size, foot_of};
use crate::reclassify::Reclassification;
use crate::relief::{Ground, metres_of};
use crate::sheets::{Grid, Joining, Sheet, arrange, same_pixels};
use crate::style::Style;
use crate::terrain::{Survey, Terrain};

/// What to compute.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    /// Over any number of files.
    Calculate(Formula),
    /// New values for a band of one file, counted from 1.
    Reclassify {
        band: usize,
        table: Reclassification,
    },
    /// Small patches in a band of one file take the value around them.
    RemovePatches { band: usize, patches: Patches },
    /// What the heights in a band of one file say about the shape of the ground, from those of each pixel and the eight
    /// around it, or from a surface fitted to the heights `over` so many metres on each side.
    Terrain {
        band: usize,
        terrain: Terrain,
        over: Option<f64>,
    },
    /// Red, green and blue as a style shows one file, with the opacity where not all is opaque. The ranges of the style must
    /// have been found.
    Colour(Box<Style>),
    /// A statistic of the values in a band of one file within a distance of each pixel, in metres on the ground.
    Around {
        band: usize,
        statistic: Statistic,
        within: f64,
    },
    /// 1 where a band of one file stands above the ground, as buildings and trees do, and no data elsewhere: on the pixels of the
    /// file, which it has to say where they lie.
    NotGround { band: usize, filter: GroundFilter },
    /// What stands above the ground, by its kind: [`TREE_MARK`](crate::TREE_MARK) for trees and all else that is no building,
    /// [`BUILDING_MARK`](crate::BUILDING_MARK) for buildings, and no data elsewhere. What lies below the ground, such as a pit, is not marked.
    Standing { band: usize, filter: GroundFilter },
}

impl Task {
    fn name(&self) -> &'static str {
        match self {
            Task::Calculate(_) => "calculate",
            Task::Reclassify { .. } => "reclassify",
            Task::RemovePatches { .. } => "remove small patches into",
            Task::Terrain { .. }
            | Task::Colour(_)
            | Task::Around { .. }
            | Task::NotGround { .. }
            | Task::Standing { .. } => "make",
        }
    }
}

impl Task {
    /// The name of its command, for the record of how a file was made.
    fn tool(&self) -> &'static str {
        match self {
            Task::Calculate(_) => "calculate",
            Task::Reclassify { .. } => "reclassify",
            Task::RemovePatches { .. } => "sieve",
            Task::Terrain { .. } => "terrain",
            Task::Colour(_) => "colours",
            Task::Around { .. } => "around",
            Task::NotGround { .. } | Task::Standing { .. } => "not-ground",
        }
    }

    /// What it does, in words, for the record of how a file was made. `files` are those a formula names.
    fn settings(&self, files: &[Named]) -> Vec<Said> {
        let said = |name: &str, value: String| Said {
            name: name.to_owned(),
            value,
        };
        let band = |band: &usize| said("Band", band.to_string());
        match self {
            Task::Calculate(formula) => {
                let mut all = vec![said("Formula", formula.text().to_owned())];
                for file in files {
                    all.push(said(file.name, name_of(&file.raster.info().path)));
                }
                all
            }
            Task::Reclassify {
                band: number,
                table,
            } => {
                let limit =
                    |limit: Option<f64>| limit.map_or_else(|| "any".to_owned(), number_text);
                let rows = (table.rows().iter()).map(|row| {
                    let new = row.new.map_or_else(|| "no data".to_owned(), number_text);
                    format!("{} to {}: {new}", limit(row.from), limit(row.to))
                });
                let others = match table.keeps_others() {
                    true => "kept",
                    false => "no data",
                };
                vec![
                    band(number),
                    said("Table", rows.collect::<Vec<_>>().join("; ")),
                    said("Other values", others.to_owned()),
                ]
            }
            Task::RemovePatches {
                band: number,
                patches,
            } => vec![
                band(number),
                said(
                    "Smallest patch kept",
                    format!("{} pixels", patches.smallest),
                ),
                said(
                    "Neighbours",
                    match patches.with_corners {
                        true => "with corners",
                        false => "sides only",
                    }
                    .to_owned(),
                ),
            ],
            &Task::Terrain {
                band: number,
                terrain,
                over,
            } => {
                let mut said_of = vec![band(&number), said("Measure", terrain.words())];
                if let Some(over) = over {
                    let over = format!("{} m", crate::identify::number_text(over));
                    said_of.push(said("Over a distance of", over));
                }
                said_of
            }
            Task::Colour(_) => vec![said(
                "Colours",
                "as the style of the layer shows them".to_owned(),
            )],
            &Task::Around {
                band: number,
                statistic,
                within,
            } => vec![
                band(&number),
                said("Statistic", statistic.words().to_owned()),
                said("Within", format!("{} m", number_text(within))),
            ],
            Task::NotGround {
                band: number,
                filter,
            } => vec![band(number), said("Not ground", filter.words())],
            Task::Standing {
                band: number,
                filter,
            } => vec![
                band(number),
                said("Not ground", filter.words()),
                said(
                    "Kinds",
                    "1 for trees and others, 2 for buildings".to_owned(),
                ),
            ],
        }
    }
}

/// What [`compute`] would make. Reads none or few of the pixels.
pub fn preview_computed(task: &Task, files: &[Named], options: &ConvertOptions) -> Result<Outlook> {
    let plan = planned(task, files, options)?;
    let used = plan.sources();
    let first = used[0].info().crs.as_ref();
    Ok(plan.foretell(&used, options.wanted_crs().or(first)))
}

/// Writes a new file, and checks it before it takes its name. Values are those that the bands stand for, with
/// their scale and offset. Where several files are used, it lies where all have data, in the coordinate system of the first
/// one, with the pixels of the one with the finest ones, unless the options say otherwise.
pub fn compute(
    task: &Task,
    files: &[Named],
    result: &Path,
    options: &ConvertOptions,
    on_progress: OnProgress,
) -> Result<()> {
    let sources: Vec<&Path> = (files.iter())
        .map(|file| file.raster.info().path.as_path())
        .chain(options.made_from.iter().map(PathBuf::as_path))
        .collect();
    let options = &options.for_file(result)?;
    write_new(&sources, result, options.overwrite, |new| {
        if let &(Task::NotGround { band, filter } | Task::Standing { band, filter }) = task {
            let tells_kinds = matches!(task, Task::Standing { .. });
            let found = if tells_kinds { 0.3 } else { 0.5 };
            let [file] = files else {
                return Err(Error::new("it takes one file"));
            };
            check_own_pixels(options)?;
            let source = file.raster;
            let ground =
                Provisional::of(source, band, &filter, &mut |done| on_progress(done * found))?;
            let aside = new.path().with_file_name("geotiffy-ground");
            ground.write(source, &aside)?;
            let coarse = Raster::open(&aside)?;
            let judging = Judging {
                threshold: filter.threshold,
                scalar: filter.scalar,
                unit: ground.unit,
            };
            let roofs = match tells_kinds {
                true => {
                    let part = &mut |done| on_progress(found + done * (0.5 - found));
                    let (cells, roofs) = buildings(source, band, &ground, judging, part)?;
                    let aside = new.path().with_file_name("geotiffy-buildings");
                    cells.write(&[&roofs], source, &aside)?;
                    Some(Raster::open(&aside)?)
                }
                false => None,
            };
            let mut plan = judged(source, band, (&coarse, roofs.as_ref()), judging, options)?;
            if options.record {
                let recording = options.recording(task.tool(), &[source]);
                plan.record(recording.with_first(task.settings(files)));
            }
            plan.check_room(new, options.compression)?;
            return plan.write(new, options, &mut |done| on_progress(0.5 + done * 0.5));
        }
        let mut plan = planned(task, files, options)?;
        if options.record {
            let rasters: Vec<&Raster> = files.iter().map(|file| file.raster).collect();
            let recording = options.recording(task.tool(), &rasters);
            plan.record(recording.with_first(task.settings(files)));
        }
        plan.check_room(new, options.compression)?;
        let Task::RemovePatches { patches, .. } = task else {
            return plan.write(new, options, on_progress);
        };
        let path = plan.write_aside(new, &mut |done| on_progress(done * 0.3))?;
        patches.remove(&path, &mut |done| on_progress(0.3 + done * 0.4))?;
        let pixels = Raster::open(&path)?;
        let rest = &mut |done| on_progress(0.7 + done * 0.3);
        store_again(&pixels, new, options, true, plan.recording.clone(), rest)
    })
    .map_err(|error| {
        let doing = format_args!("cannot {} {}", task.name(), result.display());
        about_making(error, doing)
    })
}

pub(crate) fn planned<'a>(
    task: &Task,
    files: &[Named<'a>],
    options: &ConvertOptions,
) -> Result<Plan<'a>> {
    if options.fill_gaps.is_some() {
        return Err(Error::new("gaps are filled in a step of its own"));
    }
    if !options.bands.is_empty() {
        return Err(Error::new("the task says which bands the result has"));
    }
    let only = || match files {
        [file] => Ok(file.raster),
        _ => Err(Error::new("it takes one file")),
    };
    match task {
        Task::Calculate(formula) => {
            let program = formula.bind(files)?;
            let inputs: Vec<Input> = (program.inputs.iter())
                .map(|&(file, band)| Input {
                    source: files[file].raster,
                    band,
                })
                .collect();
            let numbers = match program.is_truth() {
                true => Numbers::UInt8,
                false => match inputs.iter().any(|input| has_many_digits(input.about())) {
                    true => Numbers::Float64,
                    false => Numbers::Float32,
                },
            };
            // Only what all of them name. A file on a grid in feet that does not name its unit goes on counting in feet.
            let mut units = inputs.iter().map(|input| input.about().unit.as_deref());
            let first = units.next().flatten().unwrap_or_default();
            let unit = match program.keeps_unit() && units.all(|unit| unit == Some(first)) {
                true => first.to_owned(),
                false => String::new(),
            };
            let working = Working {
                numbers,
                has_classes: program.is_truth(),
                can_make_gaps: program.can_make_gaps(),
                rule: WorkRule::Formula(program),
                unit,
            };
            working.plan(&inputs, sheets(&inputs), options)
        }
        Task::Reclassify { band, table } => {
            let source = only()?;
            let about = source.number_band(*band)?;
            let is_plain = about.conversion == (1.0, 0.0);
            let old = Numbers::named(&about.data_type).filter(|_| is_plain);
            let working = Working {
                numbers: table.numbers(old),
                has_classes: table.gives_classes(),
                can_make_gaps: table.can_make_gaps(),
                rule: WorkRule::Table(
                    table.lookup(Numbers::named(&about.data_type), about.conversion),
                ),
                unit: String::new(),
            };
            let inputs = [Input {
                source,
                band: *band,
            }];
            working.plan(&inputs, sheets(&inputs), options)
        }
        Task::RemovePatches { band, patches } => {
            let source = only()?;
            source.number_band(*band)?;
            patches.check()?;
            let options = ConvertOptions {
                bands: vec![*band],
                ..options.clone()
            };
            let plan = Plan::of(&[source], None, &options, false)?;
            // Before the first step, which takes long for a small file that says it is large.
            check_rows(plan.window.width)?;
            let numbers = plan.computed.as_ref().map(|computed| computed.numbers);
            if !numbers.is_some_and(Numbers::is_whole) {
                return Err(Error::new(
                    "only whole numbers form patches: choose such a kind of number for the result, or reclassify the file first",
                ));
            }
            Ok(plan)
        }
        &Task::Terrain {
            band,
            terrain,
            over,
        } => {
            let source = only()?;
            let about = source.number_band(band)?;
            if !terrain.is_possible() {
                return Err(Error::new("no light can come from there"));
            }
            let unit = about.unit.clone().unwrap_or_default();
            let survey = Survey {
                terrain,
                ground: Ground::of(source),
                unit: match terrain.needs_metres() {
                    true => metres_of(about.height_unit())?,
                    // The same in every unit.
                    false => 1.0,
                },
                over,
            };
            survey.check()?;
            let working = Working {
                numbers: terrain.numbers(),
                has_classes: false,
                // Where too few heights around a pixel have data for a fit.
                can_make_gaps: terrain == Terrain::Aspect || over.is_some(),
                unit: terrain.unit(&unit),
                rule: WorkRule::Terrain(survey),
            };
            let inputs = [Input { source, band }];
            working.plan(&inputs, sheets(&inputs), options)
        }
        Task::Colour(style) => {
            let source = only()?;
            style.check(source.info())?;
            for band in style.bands() {
                source.number_band(band)?;
            }
            if options.numbers.is_some_and(|it| it != Numbers::UInt8) || options.fit != Fit::Refuse
            {
                return Err(Error::new("colours are whole numbers of 8 bits"));
            }
            let colouring = Colouring::new(source, style, Ground::of(source));
            let inputs: Vec<Input> = (style.bands().into_iter())
                .map(|band| Input { source, band })
                .collect();
            // Unlike in a formula, the opacity band hides its own pixels too, as it does on the map.
            let sheet = Sheet {
                has_classes: style.has_codes(),
                ..Sheet::new(
                    source,
                    style.bands(),
                    (0..inputs.len()).collect(),
                    source.hiding_band(),
                )
            };
            let working = Working {
                numbers: Numbers::UInt8,
                has_classes: style.has_codes(),
                can_make_gaps: colouring.can_hide(),
                unit: String::new(),
                rule: WorkRule::Colours(Box::new(colouring)),
            };
            working.plan(&inputs, vec![sheet], options)
        }
        &Task::Around {
            band,
            statistic,
            within,
        } => {
            let source = only()?;
            let neighbourhood = Neighbourhood::of(source, band, statistic, within)?;
            let about = source.number_band(band)?;
            let numbers = match statistic {
                Statistic::MostCommon => {
                    Numbers::named(&about.data_type).unwrap_or(Numbers::Float64)
                }
                _ if has_many_digits(about) => Numbers::Float64,
                _ => Numbers::Float32,
            };
            let working = Working {
                numbers,
                has_classes: statistic == Statistic::MostCommon,
                // Each pixel with data has itself around it.
                can_make_gaps: false,
                unit: about.unit.clone().unwrap_or_default(),
                rule: WorkRule::Around(neighbourhood),
            };
            let inputs = [Input { source, band }];
            working.plan(&inputs, sheets(&inputs), options)
        }
        Task::NotGround { band, filter } | Task::Standing { band, filter } => {
            // What it would make; `compute` works out the ground first.
            let source = only()?;
            source.number_band(*band)?;
            filter.check()?;
            check_own_pixels(options)?;
            if source.transform().is_none() {
                return Err(Error::new(
                    "the file does not say where it lies, so nothing in it is a length on the ground",
                ));
            }
            let working = Working {
                numbers: Numbers::UInt8,
                has_classes: true,
                can_make_gaps: true,
                unit: String::new(),
                rule: WorkRule::Same,
            };
            let inputs = [Input {
                source,
                band: *band,
            }];
            working.plan(&inputs, sheets(&inputs), options)
        }
    }
}

/// What stands above the ground is found on the pixels of the file, and only the area kept may differ.
fn check_own_pixels(options: &ConvertOptions) -> Result<()> {
    if options.wanted_crs().is_some() || options.pixel_size.is_some() || options.like.is_some() {
        return Err(Error::new(
            "what is not ground is found on the pixels of the file: they cannot be other ones",
        ));
    }
    if options
        .numbers
        .is_some_and(|numbers| numbers != Numbers::UInt8)
    {
        return Err(Error::new(
            "what is not ground is marked with a whole number of 8 bits",
        ));
    }
    Ok(())
}

/// Each pixel of a band against the ground worked out on cells, which `coarse` holds as heights and slopes, brought onto the
/// pixels of the band between the middles of the cells. `roofs` is 1 where buildings are and 0 elsewhere, to tell kinds.
fn judged<'a>(
    source: &'a Raster,
    band: usize,
    (coarse, roofs): (&'a Raster, Option<&'a Raster>),
    judging: Judging,
    options: &ConvertOptions,
) -> Result<Plan<'a>> {
    let working = Working {
        numbers: Numbers::UInt8,
        has_classes: true,
        can_make_gaps: true,
        unit: String::new(),
        rule: match roofs {
            None => WorkRule::NotGround(judging),
            Some(_) => WorkRule::Standing(judging),
        },
    };
    let mut inputs = vec![
        Input { source, band },
        Input {
            source: coarse,
            band: 1,
        },
        Input {
            source: coarse,
            band: 2,
        },
    ];
    inputs.extend(roofs.map(|source| Input { source, band: 1 }));
    let options = ConvertOptions {
        resampling: Some(Resampling::Bilinear),
        ..options.clone()
    };
    working.plan_on(&inputs, sheets(&inputs), &options, true)
}

/// How to read what the values of a band stand for. Of the options, those count that say where the pixels lie.
pub(crate) fn values_of<'a>(
    source: &'a Raster,
    band: usize,
    options: &ConvertOptions,
) -> Result<Plan<'a>> {
    source.number_band(band)?;
    if options.like.is_some() {
        return Err(Error::new(
            "lines and polygons are drawn on the pixels of their raster, or on new ones of a size, and not on those of another file",
        ));
    }
    let working = Working {
        numbers: Numbers::Float64,
        has_classes: false,
        can_make_gaps: false,
        unit: String::new(),
        rule: WorkRule::Same,
    };
    let inputs = [Input { source, band }];
    let options = ConvertOptions {
        cut: options.cut.clone(),
        crs: options.crs.clone(),
        pixel_size: options.pixel_size,
        resampling: options.resampling,
        ..Default::default()
    };
    working.plan(&inputs, sheets(&inputs), &options)
}

/// How to read what the values of one or two bands stand for, on the pixels of the first one. `has_zones` says that between two
/// values of the second one lies no meaning.
pub(crate) fn values_together<'a>(
    bands: &[(&'a Raster, usize)],
    has_zones: bool,
) -> Result<Plan<'a>> {
    side_by_side(bands, has_zones, true)
}

/// How to read what the values of bands of several files stand for, on the finest pixels that one of the files has.
pub(crate) fn values_on_finest<'a>(bands: &[(&'a Raster, usize)]) -> Result<Plan<'a>> {
    side_by_side(bands, false, false)
}

fn side_by_side<'a>(
    bands: &[(&'a Raster, usize)],
    has_zones: bool,
    keeps_first: bool,
) -> Result<Plan<'a>> {
    let inputs: Vec<Input> = (bands.iter())
        .map(|&(source, band)| Input { source, band })
        .collect();
    let mut sheets = sheets(&inputs);
    for sheet in &mut sheets {
        sheet.has_classes = has_zones && sheet.slots.contains(&1);
    }
    let working = Working {
        numbers: Numbers::Float64,
        has_classes: false,
        can_make_gaps: false,
        unit: String::new(),
        rule: WorkRule::Same,
    };
    working.plan_on(&inputs, sheets, &ConvertOptions::default(), keeps_first)
}

/// Whether 32 bits are too few for the fractions that come of its values.
fn has_many_digits(band: &BandInfo) -> bool {
    ["UInt32", "Int32", "UInt64", "Int64", "Float64"].contains(&band.data_type.as_str())
}

/// A band, counted from 1.
#[derive(Clone, Copy)]
struct Input<'a> {
    source: &'a Raster,
    band: usize,
}

impl<'a> Input<'a> {
    fn about(&self) -> &'a BandInfo {
        &self.source.info().bands[self.band - 1]
    }

    /// Whether it is the band that hides pixels of the others.
    fn is_hiding(&self) -> bool {
        self.source.hiding_band() == Some(self.band)
    }
}

struct Working {
    rule: WorkRule,
    /// What the result has unless another kind is asked for.
    numbers: Numbers,
    /// Whether the result has values between which lies no meaning.
    has_classes: bool,
    /// Whether a pixel can end up without data that had some.
    can_make_gaps: bool,
    /// What the result is measured in, unless nothing says so.
    unit: String,
}

impl Working {
    /// `sheets` hold the inputs, in the same order.
    fn plan<'a>(
        self,
        inputs: &[Input<'a>],
        sheets: Vec<Sheet<'a>>,
        options: &ConvertOptions,
    ) -> Result<Plan<'a>> {
        self.plan_on(inputs, sheets, options, false)
    }

    /// With `keeps_first` on the pixels of the first file, and otherwise on the finest ones.
    fn plan_on<'a>(
        self,
        inputs: &[Input<'a>],
        sheets: Vec<Sheet<'a>>,
        options: &ConvertOptions,
        keeps_first: bool,
    ) -> Result<Plan<'a>> {
        let mut sources: Vec<&Raster> = Vec::new();
        for sheet in &sheets {
            if !sources
                .iter()
                .any(|known| std::ptr::eq(*known, sheet.source))
            {
                sources.push(sheet.source);
            }
        }
        for source in &sources {
            let mut bands = source.info().bands.iter();
            (check_is_one_image(source))
                .and_then(|()| bands.try_for_each(|band| check_block_size(band.block_size)))
                .and_then(|()| check_can_be_computed(source))
                .map_err(|error| match sources.len() {
                    1 => error,
                    _ => error.context(source.info().path.display()),
                })?;
        }
        check_pixel_size(options.pixel_size)?;
        options.check_like()?;
        let numbers = options.numbers.unwrap_or(self.numbers);
        let gives_colours = matches!(self.rule, WorkRule::Colours(_));
        let layers = if gives_colours { 3 } else { 1 };
        check_storing(options, Some(numbers), layers, false)?;

        let first = sources[0];
        let Common {
            sheets,
            grid,
            resampling,
        } = common_grid(sheets, &sources, options, keeps_first)?;
        let mut places = vec![grid.whole(); inputs.len()];
        for sheet in &sheets {
            for &slot in &sheet.slots {
                places[slot] = sheet.place;
            }
        }
        let reach = match &self.rule {
            WorkRule::Formula(program) => program.reach(&places),
            _ => Some(places[0]),
        };
        let reach = reach.ok_or_else(|| {
            Error::new("no pixel can have a value: the files do not overlap where the formula needs them all")
        })?;
        let own = first.info().crs.as_ref();
        let wanted = options.crs_of_result(own)?;
        let new_crs = match (own, wanted.as_deref()) {
            (Some(own), Some(new)) => Conversion::between(own, new)?.map(|_| new),
            (_, new) => new,
        };
        let crs = new_crs.or(own);
        let (window, fill) = kept(options.cut.as_ref(), grid, crs)?;
        // On the pixels of another file, the result has all of them, also where it has no data.
        let window = match options.like {
            Some(_) => window,
            None => (window.overlap(reach))
                .ok_or_else(|| Error::new("the area to keep lies outside the files"))?,
        };

        let inputs_have_gaps = sheets.iter().any(|sheet| {
            sheet.opacity.is_some()
                || sheet.source.info().has_mask
                || sheet.warped.is_some()
                || sheet.has_fractions()
                || sheet.bands().any(|band| band.nodata.is_some())
                || window.overlap(sheet.place) != Some(window)
        });
        let has_gaps = inputs_have_gaps || fill.is_some() || self.can_make_gaps;
        let is_jpeg = matches!(options.compression, Compression::Jpeg { .. });
        let shades = matches!(
            self.rule,
            WorkRule::Terrain(Survey {
                terrain: Terrain::Hillshade(_),
                ..
            })
        );
        // Only 1 and 2 are results.
        let marks = matches!(self.rule, WorkRule::NotGround(_) | WorkRule::Standing(_));
        let marking = if !numbers.is_whole() {
            Marking::Nodata(f64::NAN)
        } else if !has_gaps {
            Marking::None
        } else if gives_colours && !is_jpeg {
            Marking::Opacity
        } else if (shades || marks)
            && !options.compression.loses_detail()
            && !options.format.takes_no_nodata(Some(numbers))
        {
            // The darkest shadow is 1.
            Marking::Nodata(0.0)
        } else {
            // No value is safe to stand for no data, since any can be a result.
            Marking::Mask
        };
        let picked: Vec<usize> = match marking {
            Marking::Opacity => (1..=layers + 1).collect(),
            _ => (1..=layers).collect(),
        };
        let is_placed = first.transform().is_some();
        let transform = is_placed.then(|| moved(grid.transform, window));
        let crs = match crs {
            Some(crs) => Some(crs.reference()?),
            None => None,
        };
        // Heights that name no unit count in that of their system, which the result names where its own says another.
        let keeps_unit = match &self.rule {
            WorkRule::Formula(program) => program.keeps_unit(),
            WorkRule::Around(_) => !self.has_classes && !self.numbers.is_whole(),
            _ => false,
        };
        let of_crs = inputs[0].about().unit_of_crs;
        let unit = match (&crs, new_crs) {
            (Some(crs), Some(_))
                if keeps_unit
                    && of_crs != foot_of(crs)
                    && (inputs.iter().map(Input::about))
                        .all(|it| it.unit.is_none() && it.unit_of_crs == of_crs) =>
            {
                Some(of_crs.unwrap_or("m"))
            }
            _ => None,
        };
        let mut rule = self.rule;
        if resampling.is_some() {
            // The pixels are no longer those of the file.
            let ground = Ground::under(crs.as_ref(), grid.transform, grid.size);
            match &mut rule {
                WorkRule::Terrain(survey) => {
                    survey.ground = ground;
                    survey.check()?;
                }
                WorkRule::Colours(colouring) => colouring.ground = ground,
                WorkRule::Around(neighbourhood) => {
                    neighbourhood.ground = ground;
                    neighbourhood.check()?;
                }
                WorkRule::Formula(_)
                | WorkRule::Table(_)
                | WorkRule::NotGround(_)
                | WorkRule::Standing(_)
                | WorkRule::Same => {}
            }
        }
        Ok(Plan {
            source: first,
            picked: picked.clone(),
            window,
            transform,
            pixel_bytes: numbers.bytes() * picked.len(),
            resampling,
            has_classes: self.has_classes,
            recording: None,
            computed: Some(Computed {
                unit: None,
                bands: (inputs.iter().map(|input| (input.source, input.band))).collect(),
                names: Vec::new(),
                crs,
                transform,
                grid: grid.size,
                window,
                colours: (1..=inputs.len()).collect(),
                opacity: (marking == Marking::Opacity).then_some(layers + 1),
                picked,
                gaps: None,
                work: Some(Work {
                    rule,
                    unit: unit.map_or(self.unit, str::to_owned),
                    conversions: (inputs.iter().map(|input| input.about().conversion)).collect(),
                }),
                fill,
                numbers,
                fit: options.fit,
                marking,
                other_markings: None,
                recording: None,
                sheets,
            }),
        })
    }
}

/// One for the bands of each file. A band that hides the pixels of the others does not hide its own.
fn sheets<'a>(inputs: &[Input<'a>]) -> Vec<Sheet<'a>> {
    let mut sheets: Vec<Sheet> = Vec::new();
    for (slot, input) in inputs.iter().enumerate() {
        let opacity = input.source.hiding_band().filter(|_| !input.is_hiding());
        let known = (sheets.iter_mut())
            .find(|sheet| std::ptr::eq(sheet.source, input.source) && sheet.opacity == opacity);
        match known {
            Some(sheet) => {
                sheet.colours.push(input.band);
                sheet.slots.push(slot);
            }
            None => sheets.push(Sheet::new(
                input.source,
                vec![input.band],
                vec![slot],
                opacity,
            )),
        }
    }
    sheets
}

/// The files on one grid.
struct Common<'a> {
    sheets: Vec<Sheet<'a>>,
    grid: Grid,
    resampling: Option<Resampling>,
}

fn common_grid<'a>(
    mut sheets: Vec<Sheet<'a>>,
    sources: &[&Raster],
    options: &ConvertOptions,
    keeps_first: bool,
) -> Result<Common<'a>> {
    let first = sources[0].info();
    let own = Grid {
        transform: sources[0].transform().unwrap_or(Affine::UNPLACED.0),
        size: (first.width, first.height),
    };
    if options.wanted_crs().is_some() {
        if first.crs.is_none() {
            return Err(Error::new(
                "the file has no coordinate system, so it cannot be converted to another",
            ));
        }
        if sources[0].transform().is_none() {
            return Err(Error::new(
                "the file does not say where it lies, so it cannot be converted to another coordinate system",
            ));
        }
    }
    if let Some(like) = &options.like {
        if sources[0].transform().is_none() {
            return Err(Error::new(
                "the file does not say where it lies, so it cannot have the pixels of another",
            ));
        }
        if first.crs.is_some() && like.crs.is_none() {
            return Err(Error::new(
                "the file has a coordinate system, and the one whose pixels it is to have has none",
            ));
        }
    }
    let crs = options.wanted_crs().or(first.crs.as_ref());
    // Most files: their pixels lie on each other already, also where their sides do not point north.
    let mut is_same = options.pixel_size.is_none() && options.like.is_none();
    if let Some(like) = &options.like {
        let mut all = sources.iter().map(|source| like.is_of(source));
        if all.try_fold(true, |every, is| Ok::<_, Error>(every && is?))? {
            return Ok(Common {
                sheets,
                grid: like.grid,
                resampling: None,
            });
        }
    }
    for source in sources {
        let info = source.info();
        is_same &= same_pixels(sources[0].transform(), source.transform(), own.size)
            && (info.width, info.height) == own.size
            && match (&info.crs, crs) {
                (Some(own), Some(wanted)) => Conversion::between(own, wanted)?.is_none(),
                (own, wanted) => own.is_none() && wanted.is_none(),
            };
    }
    if is_same {
        return Ok(Common {
            sheets,
            grid: own,
            resampling: None,
        });
    }
    for sheet in &mut sheets {
        sheet.has_classes |=
            sheet.bands().any(|band| band.palette.is_some()) || sheet.source.seems_classified();
    }
    let (grid, resampling) = arrange(
        &mut sheets,
        Some(Joining::AsBands),
        crs,
        (
            options.pixel_size,
            options.like.as_ref().map(|like| like.grid),
        ),
        options.resampling,
        keeps_first,
    )?;
    Ok(Common {
        sheets,
        grid,
        resampling,
    })
}
