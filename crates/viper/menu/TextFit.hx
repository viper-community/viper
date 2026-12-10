/**
 * Fits one line of text into a width: the menu's text fields clip hard at their edge, so a line
 * that doesn't fit is first set smaller, down to a floor, and then cut with "…". Pure logic over a
 * `measure(text, size)` function, so it can be checked outside a player (TextFitTest.hx).
 */
class TextFit {
	public static inline var ELLIPSIS = "…";

	/**
	 * The largest size from `size` down to `floor` at which `s` is at most `width` wide, and the
	 * text to show at that size: `s` itself, or the longest start of it that fits followed by "…".
	 */
	public static function fit(measure:String->Int->Float, s:String, width:Float, size:Int, floor:Int):{size:Int, text:String} {
		if (s == null || s == "") return {size: size, text: s};
		var sz = size;
		while (sz > floor && measure(s, sz) > width) sz--;
		if (measure(s, sz) <= width) return {size: sz, text: s};
		// Binary search for the longest start that fits with the ellipsis.
		var lo = 0, hi = s.length;
		while (lo < hi) {
			var mid = (lo + hi + 1) >> 1;
			if (measure(cut(s, mid), sz) <= width) lo = mid else hi = mid - 1;
		}
		return {size: sz, text: cut(s, lo)};
	}

	/** The first `n` characters of `s` (trailing spaces dropped, never half a surrogate pair) and "…". */
	public static function cut(s:String, n:Int):String {
		if (n > 0 && n < s.length) {
			var c = s.charCodeAt(n - 1);
			if (c >= 0xD800 && c <= 0xDBFF) n--;
		}
		var head = StringTools.rtrim(s.substr(0, n));
		return head + ELLIPSIS;
	}
}
