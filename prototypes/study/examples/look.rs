//! Imports a Modan2 library into a folder, or opens what is there, and says what is in it.
//! Usage: look FOLDER [Modan2.db]

use std::path::PathBuf;
use std::time::Instant;

use modan3_study::{Mark, Opening, Outcome, Shelf};

fn main() {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let Some(folder) = args.next() else {
        return eprintln!("the folder for the copy is missing");
    };
    let start = Instant::now();
    let opening = Opening::start(Shelf::at(folder), args.next(), || {});
    let outcome = loop {
        match opening.finished() {
            Some(outcome) => break outcome,
            None => std::thread::sleep(std::time::Duration::from_millis(5)),
        }
    };
    println!("{:?}", start.elapsed());
    let (sets, report) = match outcome {
        Outcome::Opened(sets, report) => (sets, report),
        other => return println!("{other:?}"),
    };
    if let Some(report) = report {
        println!("{report:#?}");
    }
    for s in &sets {
        let count = |test: &dyn Fn(&modan3_study::Entry) -> bool| {
            s.entries.iter().filter(|e| test(e)).count()
        };
        println!(
            "{}{} ({}D): {} specimens, {} landmarks, {} edges, curves {:?}",
            "  ".repeat(s.depth),
            s.name,
            s.dimension,
            s.entries.len(),
            s.landmarks.len(),
            s.edges.len(),
            s.counts(),
        );
        println!(
            "    pictures {}, models {}, problems {}, with landmarks open {} or absent {}, unit {:?} with {} decimals",
            count(&|e| e.picture.is_some()),
            count(&|e| e.model.is_some()),
            count(&|e| e.problem.is_some()),
            count(&|e| e.landmarks.contains(&Mark::Open)),
            count(&|e| e.landmarks.contains(&Mark::Absent)),
            s.unit,
            s.decimals,
        );
        let variables: Vec<String> = (s.variables.iter())
            .map(|v| format!("{} ({})", v.name, v.values.len()))
            .collect();
        println!("    variables {variables:?}, first by {:?}", s.grouping());
        if let Some(e) = s.entries.first() {
            println!(
                "    {} {:?} step {} {:?}",
                e.name,
                e.extent(),
                e.step(),
                e.size()
            );
        }
        match &s.study {
            Ok(study) => println!(
                "    {} analysed, settled {}, {} components: {:.6?}",
                study.analysed.len(),
                study.caution().is_none(),
                study.pca.explained.len(),
                &study.pca.explained[..study.pca.explained.len().min(4)],
            ),
            Err(why) => println!("    {why}"),
        }
    }
}
