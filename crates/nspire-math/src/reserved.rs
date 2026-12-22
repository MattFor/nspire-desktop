//! The names TI keeps for its functions, commands and constants: no variable, function or program may have one.

/// What a reserved name stands for. TI refuses each kind with an error of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reserved {
	/// `sin`, `sum`, `list▶mat`.
	Function,
	/// A command or a word of a program: `Disp`, `If`, `and`.
	Command,
	/// `π`, `true`, `ans`, `errCode`.
	Constant,
}

/// Lowercase, as TI 6.3 refuses them in `name:=1`.
const FUNCTIONS: &str = "\
	abs amorttbl angle approx approxrational arccos arccosh arccot arccoth arccsc arccsch arclen arcsec arcsech
	arcsin arcsinh arctan arctanh augment avgrc bal binomcdf binompdf ceiling centraldiff cfactor char charpoly
	chi2cdf chi2pdf colaugment coldim colnorm comdenom completesquare conj constructmat corrmat cos cosh cot coth
	count countif cpolyroots crossp csc csch csolve cumulativesum czeros dbd dbd_dmy dbd_mdy deltalist deltatmpcnv
	delvoid derivative desolve det diag dim domain dominantterm dotp eff eigvc eigvl euler exact exp expand expr
	exp▶list factor fcdf floor fmax fmin format fpart fpdf freqtable▶list frequency gcd geomcdf geompdf getdenom
	getkey getlanginfo getlockinfo getmode getnum getplatform gettype getvarinfo identity iffn imag impdif instring
	int intdiv integral interpolate invbinom invbinomn invchi2 invf invnorm invt invχ² ipart irr isprime isvoid lcm
	left libshortcut lim limit linsolve list▶mat ln log mat▶list max mean median mid min mirr mod mrow mrowadd ncr
	nderiv nderivative newlist newmat nfmax nfmin nint nom norm normalline normcdf normpdf npr npv nsolve ord part
	piecewise poisscdf poisspdf polycoeffs polydegree polyeval polygcd polyquotient polyremainder polyroots prodseq
	product propfrac p▶rx p▶ry rand randbin randint randmat randnorm randpoly randsamp real ref remain right rk23
	root rotate round rowadd rowdim rownorm rowswap rref r▶pr r▶pθ sec sech seq seqgen seqn series setmode shift
	sign simult sin sinh solve sqrt stdevpop stdevsamp string submat sum sumif sumseq system tan tangentline tanh
	taylor tcdf tcollect texpand tmpcnv tpdf trace tvmfv tvmi tvmn tvmpmt tvmpv unitv varpop varsamp warncodes when
	zeros δlist δtmpcnv ∑int ∑prn χ²cdf χ²pdf ∏ ∑ √ ∫ \u{F008}";

const COMMANDS: &str = "\
	and anova anova2way chi22way chi2gof clear clearaz clrerr copyvar cubicreg cycle define delvar disp dispat
	drawarc drawcircle drawline drawpoly drawrect drawtext else elseif endfor endfunc endif endloop endprgm endtry
	endwhile exit expreg fill fillarc fillcircle fillpoly fillrect fivenumsummary for ftest_2samp func get getstr
	goto if lbl libpriv libpub linregbx linregmx linregtintervals linregttest lnreg local lock logistic logisticd
	loop lu medmed multreg multregintervals multregtests nand nor not onevar or paintbuffer passerr plotxy powerreg
	prgm qr quadreg quartreg randseed request requeststr return send setcolor setpen setwindow sinreg sorta sortd
	stop text then tinterval tinterval_2samp try ttest ttest_2samp twovar unlock usebuffer wait while xor zinterval
	zinterval_1prop zinterval_2prop zinterval_2samp ztest ztest_1prop ztest_2prop ztest_2samp χ²2way χ²gof";

const CONSTANTS: &str = "ans errcode false infinity pi true undef void π ∞";

/// What TI keeps `name` for, in any case of letters; `None` for a name that is free. A name in a group
/// (`stat.mean`) or in a library is free.
pub fn reserved(name: &str) -> Option<Reserved> {
	// TI's own F, in FCdf and invF.
	let name = name
		.replace('Σ', "∑")
		.replace('Π', "∏")
		.to_lowercase()
		.replace('\u{F021}', "f");
	[
		(FUNCTIONS, Reserved::Function),
		(COMMANDS, Reserved::Command),
		(CONSTANTS, Reserved::Constant),
	]
	.into_iter()
	.find(|(names, _)| names.split_whitespace().any(|n| n == name))
	.map(|(_, kind)| kind)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn built_in_names_are_reserved() {
		for name in [
			"sin",
			"SUM",
			"nCr",
			"\u{F021}Cdf",
			"Σ",
			"ΔList",
			"list▶mat",
			crate::DERIVATIVE,
		] {
			assert_eq!(reserved(name), Some(Reserved::Function), "{name}");
		}
		for name in ["disp", "If", "EndPrgm", "and", "LinRegMx"] {
			assert_eq!(reserved(name), Some(Reserved::Command), "{name}");
		}
		for name in ["π", "Ans", "true"] {
			assert_eq!(reserved(name), Some(Reserved::Constant), "{name}");
		}
		// Free in TI 6.3.
		for name in [
			"d",
			"e",
			"stat",
			"stat.mean",
			"done",
			"tvm.n",
			"inf",
			"time",
			"xmin",
			"f1",
			"L1",
			"lib\\sin",
			"",
		] {
			assert_eq!(reserved(name), None, "{name}");
		}
	}
}
