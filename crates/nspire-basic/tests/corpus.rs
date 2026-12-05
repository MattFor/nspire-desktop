//! Real programs: every function and program stored in the `.tns` documents below the folders in
//! `NSPIRE_DOC_CORPUS` (TI's MyLib libraries among them) passes Check Syntax. The documents stay out of the
//! repository; without the variable the test only says it was skipped.

use std::path::{Path, PathBuf};

use nspire_doc::Document;

fn tns_files(dir: &Path, out: &mut Vec<PathBuf>) {
	let Ok(entries) = std::fs::read_dir(dir) else { return };
	for e in entries.flatten() {
		let p = e.path();
		if p.is_dir() {
			tns_files(&p, out);
		} else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("tns")) {
			out.push(p);
		}
	}
}

#[test]
fn corpus_programs_check_syntax() {
	let Some(dirs) = std::env::var_os("NSPIRE_DOC_CORPUS") else {
		eprintln!("skipped: set NSPIRE_DOC_CORPUS to folders of .tns documents");
		return;
	};
	let mut files = Vec::new();
	for d in std::env::split_paths(&dirs) {
		tns_files(&d, &mut files);
	}
	let (mut checked, mut failures) = (0, Vec::new());
	for path in files {
		let Ok(doc) = std::fs::read(&path)
			.map_err(|e| e.to_string())
			.and_then(|b| Document::open(&b).map_err(|e| e.to_string()))
		else {
			continue;
		};
		for problem in 0..doc.problem_count() {
			let Ok(p) = doc.problem(problem) else { continue };
			for v in p.variables() {
				let Some(lines) = v.body_lines() else { continue };
				checked += 1;
				if let Err(e) = nspire_basic::compile(&lines) {
					failures.push(format!(
						"{}: {}: line {:?}: {}",
						path.display(),
						v.name,
						e.line,
						e.error.display()
					));
				}
			}
		}
	}
	eprintln!("{checked} programs and functions checked");
	assert!(failures.is_empty(), "{failures:#?}");
}

/// TI's numtheory library (MyLib) runs; its objects call each other without the `numtheory\` prefix.
#[test]
fn corpus_numtheory_runs() {
	use nspire_cas::{Cas, Definition, GiacCas};
	use nspire_doc::sym::VarKind;
	use nspire_math::MathNode;
	use nspire_math::format::DisplaySettings;
	let Some(dirs) = std::env::var_os("NSPIRE_DOC_CORPUS") else {
		return;
	};
	let mut files = Vec::new();
	for d in std::env::split_paths(&dirs) {
		tns_files(&d, &mut files);
	}
	let Some(path) = files.iter().find(|p| p.file_stem().is_some_and(|s| s == "numtheory")) else {
		eprintln!("skipped: no numtheory.tns in the corpus");
		return;
	};
	if nspire_cas::locate_giac().is_none() {
		eprintln!("skipped: giac not installed");
		return;
	}
	let doc = Document::open(&std::fs::read(path).expect("readable")).expect("numtheory opens");
	let s = DisplaySettings::default();
	let mut cas = GiacCas::new();
	for v in doc.problem(0).expect("problem 1").variables() {
		if v.access().is_none() {
			continue;
		}
		let params = v
			.params
			.as_deref()
			.unwrap_or("")
			.split(',')
			.map(str::trim)
			.filter(|p| !p.is_empty())
			.map(str::to_owned)
			.collect();
		let def = match v.expr() {
			Ok(MathNode::Block { kind, lines, .. }) => Definition::Program { kind, params, lines },
			Ok(body) if v.kind == VarKind::Function => Definition::Function { params, body },
			Ok(value) => Definition::Value(value),
			Err(_) => continue,
		};
		cas.define(&format!("numtheory\\{}", v.name), def, &s).expect("defined");
	}
	for (entry, want) in [
		("numtheory\\check_type_arg(10,\"POSINT\",0)", "\"ok\""),
		("numtheory\\nextprime(10)", "11"),
		("numtheory\\prevprime(10)", "7"),
		// ponytail: divisors() needs a list of equal lists to act as a matrix (colDim, m[2,i]); the CAS layer
		// does not yet, so it is not run here.
	] {
		let node = nspire_math::parse(entry).expect("parses");
		let r = nspire_basic::run_entry(&mut cas, &node, &s, &mut nspire_basic::NoIo)
			.map(|o| nspire_math::to_linear(&o.display));
		assert_eq!(r.as_deref().ok(), Some(want), "{entry}: {r:?}");
	}
}
