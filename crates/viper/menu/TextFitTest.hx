/** Offline check of TextFit: `haxe -cp . --run TextFitTest` (no Flash player needed). */
class TextFitTest {
	static var failed = 0;

	static function check(what:String, ok:Bool) {
		if (!ok) {
			failed++;
			Sys.println("FAIL " + what);
		}
	}

	static function main() {
		// A fixed-pitch stand-in for the font: every character is 0.6 em wide.
		var measure = function(s:String, size:Int):Float return s.length * size * 0.6;

		var r = TextFit.fit(measure, "Short", 276, 19, 15);
		check("fits unchanged", r.size == 19 && r.text == "Short");

		// 30 chars at 19 px = 342 px; at 15 px = 270 px: shrinks, no cut.
		var s30 = "abcdefghijklmnopqrstuvwxyz0123";
		r = TextFit.fit(measure, s30, 276, 19, 15);
		check("shrinks to fit", r.text == s30 && measure(s30, r.size) <= 276 && (r.size == 19 || measure(s30, r.size + 1) > 276));
		check("largest size that fits", r.size == 15);
		var s28 = s30.substr(0, 28); // 28 * 0.6 * 16 = 268.8 fits, 17 doesn't
		check("one step down", TextFit.fit(measure, s28, 276, 19, 15).size == 16);

		// 60 chars never fit at the floor: cut with an ellipsis, as long as possible.
		var s60 = s30 + s30;
		r = TextFit.fit(measure, s60, 276, 19, 15);
		check("floor reached", r.size == 15);
		check("ends with ellipsis", StringTools.endsWith(r.text, TextFit.ELLIPSIS));
		check("cut fits", measure(r.text, 15) <= 276);
		var n = r.text.length - 1;
		check("cut is the longest", measure(TextFit.cut(s60, n + 1), 15) > 276);

		// Trailing spaces before the cut are dropped.
		check("rtrim at cut", TextFit.cut("Hello world", 6) == "Hello" + TextFit.ELLIPSIS);

		// Titles: 40 px bold, floor 28, 450 px field.
		r = TextFit.fit(measure, "Weaponized Aircraft Settings", 446, 40, 28);
		check("title within width", measure(r.text, r.size) <= 446 && r.size >= 28);

		// Nothing fits: just the ellipsis.
		r = TextFit.fit(measure, "Anything", 5, 19, 15);
		check("degenerate width", r.text == TextFit.ELLIPSIS);

		// Empty and null are left alone.
		check("empty", TextFit.fit(measure, "", 10, 19, 15).text == "");
		check("null", TextFit.fit(measure, null, 10, 19, 15).text == null);


		if (failed > 0) {
			Sys.println(failed + " check(s) failed");
			Sys.exit(1);
		}
		Sys.println("TextFit: all checks passed");
	}
}
