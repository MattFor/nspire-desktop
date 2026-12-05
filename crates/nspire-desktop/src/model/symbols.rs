//! Utilities ▸ Symbols: TI 6.3's character grid in TI's order. The code points come from a character table
//! read out of TI's `phoenix.dll`; screenshots of the grid (sessions U2 and U3) gave the order and the cells
//! that table lacks. TI's own UI icons (U+F100 and up: a wrench, a book, …) are left out.

/// The grid, 7 to a row as TI shows it. TI's private-use characters are the codes TI stores in documents.
pub const SYMBOLS: &str = "\
	π\u{F03F}\u{F02F}\u{F000}∞θ→\
	_▶°\u{F001}\u{F040}'∠\
	=≠<≤>≥-\
	+−*·×/÷\
	^±\u{F002}√∏∑\u{F008}\
	∫!©@#$%\
	&|\":;,.\
	?(){}[]\
	\u{F003}\u{F004}Σμσ\u{F021}χ\
	²\u{F005}₁₂₃\u{F044}ŷ\
	\u{F041}\u{F042}∆µΩΑΒ\
	ΓΔΕΖΗΘΙ\
	ΚΛΜΝΞΟΠ\
	ΡΣΤΥΦΧΨ\
	Ωαβγδεζ\
	ηθικλμν\
	ξοπρστυ\
	φχψω←↑→\
	↓↔↕↦↵⇐⇒\
	⇔⇥⇧⊿▪▫▲\
	△▴▶▸▼▾◀\
	◂◆☺★✓⫽$\
	¢£€¥¤∀∃\
	∄∅∆∇∈∉∊\
	∋∌∍∎∂∓∘\
	∙∝∟∠∡∣∤\
	∥∦∧∨∩∪∴\
	∵≃≅≈≟≡≢\
	⊂⊆⊙⊥¼½¾\
	¿¬ℂℕℙℚℝ\
	ℤℎ01234\
	56789\u{20}A\
	BCDEFGH\
	IJKLMNO\
	PQRSTUV\
	WXYZabc\
	defghij\
	klmnopq\
	rstuvwx\
	yzÀÁÂÃÄ\
	ÅÆÇÈÉÊË\
	ÌÍÎÏÐÑÒ\
	ÓÔÕÖØÙÚ\
	ÛÜÝÞßàá\
	âãäåæçè\
	éêëìíîï\
	ðñòóôõö\
	øùúûüýþ\
	ÿĀāĂăĄą\
	ĆćĈĉĊċČ\
	čĎďĐđĒē\
	ĔĕĖėĘęĚ\
	ěĜĝĞğĠġ\
	ĢģĤĥĦħĨ\
	ĩĪīĬĭĮį\
	İıĲĳĴĵĶ\
	ķĸĹĺĻļĽ\
	ľĿŀŁłŃń\
	ŅņŇňŉŊŋ\
	ŌōŎŏŐőŒ\
	œŔŕŖŗŘř\
	ŚśŜŝŞşŠ\
	šŢţŤťŦŧ\
	ŨũŪūŬŭŮ\
	ůŰűŲųŴŵ\
	ŶŸŹźŻżŽ\
	žſǺǻǼǽǾ\
	ǿ⁰¹²³⁴⁵\
	⁶⁷⁸⁹⁺⁻\u{F005}\
	⁽⁾ªⁱⁿº₀\
	₁₂₃₄₅₆₇\
	₈₉₊₋₍₎\u{F043}\
	\\•‣…~\u{A0}¡\
	¦§¨`\u{AD}®™\
	¯´¶¸«»‹\
	›\u{2009}–—‘’“\
	”‚„\
";

#[cfg(test)]
mod tests {
	use super::SYMBOLS;

	#[test]
	fn grid_follows_ti() {
		let all: Vec<char> = SYMBOLS.chars().collect();
		assert_eq!(all.len(), 535);
		assert_eq!(all[..7].iter().collect::<String>(), "π\u{F03F}\u{F02F}\u{F000}∞θ→");
		// The digits, then A-Z and a-z, as in TI's grid.
		let s: String = all.iter().collect();
		assert!(s.contains("0123456789 ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"));
		// Every private-use character has a Unicode stand-in, so it never shows as a missing glyph.
		for c in all.into_iter().filter(|c| ('\u{E000}'..='\u{F8FF}').contains(c)) {
			assert!(c < '\u{F100}', "TI icon {c:?}");
			assert_ne!(nspire_math::chars::to_unicode(&c.to_string()), c.to_string(), "{c:?}");
		}
	}
}
