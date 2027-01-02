# From a survey to what you hand over

A survey is not finished when the map is. Somebody has to act on what it shows: a step that people trip on, water that stands on a path, a crack in a wall.
Geotiffy keeps these as **findings**: one list for a site, whatever found them, with photos, a report to print, and a way to hand everything to somebody else.

This page goes through it once, in the window. The same can be done [in a script](#the-same-in-a-script), with the command line or Python.

## 1. Start the list

Open the orthophoto and the surface model of the site. "Findings" in the menu "View" opens the panel, and "New file of findings" asks where to keep them.
Beside the files of the survey is a good place.

The file is a GeoPackage of points, so QGIS, ArcGIS and every other program for maps opens it. It is written with every change: there is nothing to save.
Save the project too ("Save project" in the menu "File"), and it opens the findings with the map next time.

Under "The survey", type the date, the equipment and the conditions once. They stand at the top of the report, as evidence for what follows.

## 2. Add what you found

"Add a finding", then a click on the map, puts a numbered mark there. Below the list, say what it is:

- **How serious it is,** in your own words. A new file has "Watch", "Repair", "Urgent" and "Safety hazard"; "Levels" changes them to the words that you and your client use.
- **What to do, and who does it.**
- **What was measured, and the limit for it:** "Measured:" takes a number and its unit, "On the survey" or "On site" says where it is from, and "Limit:" what it may be
  at most or has to be at least. "Limit from:" names the rule or the document that says so. The panel then says whether the finding passes.
  Geotiffy knows no rules: which one holds at a place is yours to say, and the report names the one you typed.
- **What became of it:** "Open", "Fixed", or "Checked again" after a second visit. The mark on the map turns grey, then green.

A tape on site reads a low step more exactly than a survey from the air does. Measure what matters with it, and say "On site".

Water that stands after rain comes into the list by itself: in the job "Find standing water", choose a pond, and "Add to findings" under "On site" takes its place,
its depth and your note along.

## 3. Add the photos

"Add photos" under a finding takes JPEG or PNG pictures. Each is copied into a folder beside the file of findings (`site-photos` for `site.gpkg`), and your
original stays as it is.

After a visit with many photos, "Add photos by their place" is faster: a photo of a phone or a drone says where it was taken, so each is offered to the finding
nearest to it, within 15 m, or makes a new finding where it was taken. You see the list before anything is added, and can send a photo elsewhere or leave it out.

While a finding is chosen, the map shows where each of its photos was taken, and where the camera looked.

An iPhone saves HEIC pictures unless it is told otherwise, and Geotiffy does not read those: set the camera to "Most Compatible" in the settings of the phone, or save the pictures as JPEG.

## 4. Point at it, and hide what is nobody's business

A click on a small photo shows it large, with tools above it:

- "Arrow", "Circle" and "Text" point at what the photo is about, in red, yellow, white or black. Drag on the photo for an arrow or a circle; for text, type the
  words and click where they begin.
- "Blur" hides what nobody else is to see: a face, a number plate, the sign of a neighbour. Drag over it. It becomes a few large squares of one colour each, and
  what was there cannot be worked out from them.
- "Undo" takes the last change back, and a mark chosen in the list goes with "Take away".

Your photo is never changed. The marks are kept in a small file beside it, and are put onto the picture wherever it is shown. "Save a copy" writes the marked
photo as a picture of its own, which holds pixels and nothing else: neither where it was taken, nor when or with what.

## 5. Make the report

"Report" in the panel, then "Save the report", writes one page for a browser. It holds everything in one file and runs no script, so it can be sent as it is:

- how many findings there are, by how serious they are and by what became of them, and what is known of the survey;
- a map with their numbers, over the topmost picture of your map;
- a list, and then each finding with what was measured against its limit, what to do, who does it, and its photos with your marks.

To make a PDF, open the page in a browser and print it to PDF. The pages are yours to set, not the browser's: "On each page:" says whether a printed page holds
as many findings as fit, one, or two, and "Starts a new page in the report" on a finding begins a page there. No finding is cut across two pages.

The photos in the report are pictures alone. Where they were taken, the camera and all else that their files say stay behind.

"Save as CSV" writes the same findings as a table for a spreadsheet.

## 6. Hand it all over

Who has Geotiffy can have more than the report. "Pack to share" in the menu "File" puts the project, the files of all its layers, the findings and their photos
into one folder, or into one zip file with "As one zip file". It opens on another computer as it is here. "With the report" puts the report and the table beside
it, for those who have no Geotiffy.

Read what the panel says before you pack:

- **Photos go as they are,** with what they say of their place, their time and the camera. Take out of a finding what should not leave.
- **A photo with a blur is written anew** for the pack, with the blur in its pixels, and says only its place, its direction and its time. What you hid never
  leaves your computer. Such a photo is at most 4096 pixels long in the pack.
- A basemap is not packed: it is drawn from the internet where the pack is opened, too.

Nothing is changed where it lies, and a folder that holds anything is never written into.

## The same in a script

Everything above is in the command line and in Python as well, for work that repeats, or for an AI agent that does it for you.

```
geotiffy findings site.gpkg --new --crs 25833
geotiffy findings site.gpkg --surveyed 2027-01-31 --equipment "Drone, 2 cm" --conditions "Dry, a day after rain"
geotiffy findings site.gpkg --add --at 391500,5817500 --title "A step at the joint" --level urgent --to-do "Grind the edge" --who "The contractor" --measured 1.25 --limit 0.5 --unit in --measured-by site --limit-from "The client's rule for paths"
geotiffy findings site.gpkg --change 1 --photo IMG_0042.jpg
geotiffy marks site-photos/IMG_0042.jpg --arrow 0.2,0.8,0.45,0.6 --blur 0.6,0.3,0.9,0.5
geotiffy findings site.gpkg --report report.html --under orthophoto.tif --per-page 2 --csv findings.csv
geotiffy pack site.geotiffy delivery.zip --report
```

[`findings`](command-line.md#findings), [`marks`](command-line.md#marks) and [`pack`](command-line.md#pack) describe every option, and what they say in JSON.

In Python:

```python
import geotiffy

findings = geotiffy.Findings(crs=25833)
findings.surveyed, findings.equipment, findings.conditions = "2027-01-31", "Drone, 2 cm", "Dry, a day after rain"
step = geotiffy.Finding(391500, 5817500, "A step at the joint", level="Urgent", to_do="Grind the edge", who="The contractor")
step.measured, step.unit, step.measured_by = 1.25, "in", "site"
step.limit, step.limit_from = 0.5, "The client's rule for paths"
findings.findings.append(step)
findings.save("site.gpkg")

# A photo is copied into the folder beside the file, and marked there.
name = geotiffy.Findings.keep_photo("site.gpkg", "IMG_0042.jpg")
step.photos.append(name)
findings.save("site.gpkg", overwrite=True)
copy = f"{geotiffy.Findings.photo_folder('site.gpkg')}/{name}"
geotiffy.write_photo_marks(copy, [
    geotiffy.PhotoMark("arrow", (0.2, 0.8), (0.45, 0.6)),
    geotiffy.PhotoMark("blur", (0.6, 0.3), (0.9, 0.5)),
])

findings.save_report("report.html", file="site.gpkg", under="surface.tif", per_page=2)
findings.save_csv("findings.csv")

# The map with the findings, and all of it in one zip file.
project = geotiffy.Project([geotiffy.Layer("surface.tif")], findings="site.gpkg")
project.save("site.geotiffy")
pack = project.pack("delivery.zip", report=True)
print(len(pack.files), pack.notes)
```

[The guide to Python](python.md#findings) has the rest.
