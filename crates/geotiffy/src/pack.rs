use std::error::Error;
use std::path::PathBuf;

use clap::Args;
use geotiffy_core::{PackReport, PerPage, Project};
use serde_json::json;

use crate::output;
use crate::progress::Progress;

#[derive(Args)]
pub struct Arguments {
    /// The project to pack. It is only read, and so are its files
    project: PathBuf,
    /// Where to write the pack: a folder, or one zip file when the name ends in .zip. The project in it has the name of the
    /// pack. It may be left out with --list
    #[arg(required_unless_present = "list")]
    result: Option<PathBuf>,
    /// Only say what the pack would hold, and write nothing
    #[arg(long)]
    list: bool,
    /// Put the report of the findings and their table into the pack, for who has no Geotiffy: a page for a browser and a CSV file
    #[arg(long)]
    report: bool,
    /// For --report: what stands at its top, in place of "Findings"
    #[arg(long, value_name = "TEXT", requires = "report")]
    report_title: Option<String>,
    /// For --report: how many findings a printed page holds: 1, 2, or as many as fit
    #[arg(long, value_name = "1|2|fit", value_parser = per_page, requires = "report")]
    per_page: Option<PerPage>,
    /// For --report: a raster that its map shows under the numbers, such as the orthophoto
    #[arg(long, value_name = "RASTER", requires = "report")]
    under: Option<PathBuf>,
    /// Read the files of the project that lie on other computers, which Windows offers your login. Only for a project
    /// you trust
    #[arg(long)]
    other_computers: bool,
    /// Replace a zip file that exists. A folder that holds anything is never replaced
    #[arg(long)]
    overwrite: bool,
    /// Print what was packed as JSON
    #[arg(long)]
    json: bool,
}

fn per_page(text: &str) -> Result<PerPage, String> {
    PerPage::named(text).ok_or_else(|| "a printed page holds 1, 2 or fit".to_owned())
}

pub fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let project = Project::load(&arguments.project)?;
    let computers = project.other_computers(&std::path::absolute(&arguments.project)?);
    if !computers.is_empty() && !arguments.other_computers {
        return Err(format!(
            "the project {} names files on other computers: {}. If you trust it, give --other-computers",
            arguments.project.display(),
            computers.join(", ")
        )
        .into());
    }
    let packing = project.packing()?;
    // A project of somebody else can name any file of this computer: what comes from outside its folder is said.
    let home = std::path::absolute(&arguments.project)?;
    let outside: Vec<&std::path::Path> = (packing.files().iter())
        .filter(|file| {
            !home
                .parent()
                .is_some_and(|home| file.from.starts_with(home))
        })
        .map(|file| file.from.as_path())
        .collect();
    let mut notes = packing.notes().to_vec();
    if let Some(first) = outside.first() {
        notes.push(match outside.len() {
            1 => format!("1 file comes from outside the folder of the project: {}", first.display()),
            count => format!(
                "{count} files come from outside the folder of the project, such as {}: --list shows them all",
                first.display()
            ),
        });
    }
    let files: Vec<_> = (packing.files().iter())
        .map(|file| json!({ "name": file.name, "from": file.from, "bytes": file.bytes }))
        .collect();
    let Some(result) = arguments.result.as_ref().filter(|_| !arguments.list) else {
        if arguments.json {
            output::print_json(&json!({
                "files": files,
                "bytes": packing.bytes(),
                "notes": notes,
            }))?;
        } else {
            let mut text = String::new();
            for file in packing.files() {
                let size = output::bytes_text(file.bytes);
                text += &format!("{size:>10}  {}  from {}\n", file.name, file.from.display());
            }
            text += &format!(
                "{} files, {}\n",
                packing.files().len(),
                output::bytes_text(packing.bytes())
            );
            output::print(&text)?;
            notes.iter().for_each(output::note);
        }
        return Ok(());
    };
    let under = (arguments.under.as_ref()).map(crate::sources::open);
    let under = under.transpose()?;
    let report = arguments.report.then(|| PackReport {
        title: arguments.report_title.as_deref().unwrap_or_default(),
        per_page: arguments.per_page.unwrap_or_default(),
        under: under.as_ref(),
    });
    let packed = {
        let mut progress = Progress::new("Packing");
        packing.save(result, report.as_ref(), arguments.overwrite, &mut |done| {
            progress.update(done)
        })?
    };
    if arguments.json {
        let (report, table) = packed.report.clone().unzip();
        output::print_json(&json!({
            "result": result,
            "zip": packed.is_zip,
            "project": packed.project,
            "report": report,
            "csv": table,
            "files": files,
            "count": packed.files,
            "bytes": packed.bytes,
            "notes": notes,
        }))?;
    } else {
        output::print(&format!(
            "Packed {} files, {}, to {}\n",
            packed.files,
            output::bytes_text(packed.bytes),
            result.display()
        ))?;
        notes.iter().for_each(output::note);
    }
    Ok(())
}
