// The wardrobe screen: a list on the left, the style of the chosen piece under it, what it is at the
// bottom left and the keys at the bottom right, over the game's picture of the character.
//
// Build: build.sh (needs Haxe 4 and Python 3); the result is ../src/screen.gfx.

import flash.display.GradientType;
import flash.display.Shape;
import flash.display.Sprite;
import flash.geom.Matrix;
import flash.text.Font;
import flash.text.TextField;
import flash.text.TextFormat;
import flash.text.TextFormatAlign;

@:font("DejaVuSans.ttf", " -~ -ÿ…‹›")
class TextFont extends Font {}

@:font("DejaVuSans-Bold.ttf", " -~ -ÿ…‹›")
class TextFontBold extends Font {}

class View extends Sprite {
	// Stage pixels (1920x1080).
	static inline var X = 64.0;
	static inline var W = 520.0;
	static inline var ROWS = 9;
	static inline var ROW_H = 62.0;
	static inline var LIST_Y = 190.0;

	var bg:Shape;
	var title:TextField;
	var sub:TextField;
	var counter:TextField;
	var labels:Array<TextField> = [];
	var details:Array<TextField> = [];
	var styleName:TextField;
	var styleHead:TextField;
	var styleCount:TextField;
	var about:TextField;
	var hints:TextField;
	var bold:String;
	var regular:String;

	public function new() {
		super();
		Font.registerFont(TextFont);
		Font.registerFont(TextFontBold);
		regular = new TextFont().fontName;
		bold = new TextFontBold().fontName;
		bg = new Shape();
		addChild(bg);
		title = text(bold, 40, 0xFFFFFF, TextFormatAlign.LEFT);
		sub = text(regular, 20, 0xB8C2D8, TextFormatAlign.LEFT);
		counter = text(regular, 20, 0xB8C2D8, TextFormatAlign.RIGHT);
		for (i in 0...ROWS) {
			labels.push(text(regular, 25, 0xFFFFFF, TextFormatAlign.LEFT));
			details.push(text(regular, 19, 0xFFFFFF, TextFormatAlign.RIGHT));
		}
		styleHead = text(regular, 19, 0xB8C2D8, TextFormatAlign.LEFT);
		styleCount = text(regular, 19, 0xB8C2D8, TextFormatAlign.RIGHT);
		styleName = text(bold, 25, 0xFFFFFF, TextFormatAlign.CENTER);
		about = text(regular, 20, 0xE4E8F0, TextFormatAlign.LEFT);
		about.wordWrap = true;
		about.multiline = true;
		hints = text(regular, 20, 0xE4E8F0, TextFormatAlign.RIGHT);
		visible = false;
	}

	function text(font:String, size:Int, color:Int, align:TextFormatAlign):TextField {
		var t = new TextField();
		t.embedFonts = true;
		t.selectable = false;
		t.defaultTextFormat = new TextFormat(font, size, color, null, null, null, null, null, align);
		addChild(t);
		return t;
	}

	function place(t:TextField, x:Float, y:Float, w:Float, h:Float, s:String, ?color:Int) {
		t.x = x;
		t.y = y;
		t.width = w;
		t.height = h;
		t.text = s;
		if (color != null) t.textColor = color;
	}

	function rect(x:Float, y:Float, w:Float, h:Float, color:Int, alpha:Float) {
		bg.graphics.beginFill(color, alpha);
		bg.graphics.drawRect(x, y, w, h);
		bg.graphics.endFill();
	}

	function fade(x:Float, y:Float, w:Float, h:Float, color:Int, from:Float, to:Float, down:Bool) {
		var m = new Matrix();
		m.createGradientBox(w, h, down ? Math.PI / 2 : 0, x, y);
		bg.graphics.beginGradientFill(GradientType.LINEAR, [color, color], [from, to], [0, 255], m);
		bg.graphics.drawRect(x, y, w, h);
		bg.graphics.endFill();
	}

	/**
	 * - `scale`: stage pixels per pixel of the 1920x1080 layout.
	 * - `rows`: one line each, `label \t detail \t 1 if worn`.
	 * - `style`: `name \t count` ("2/5"), or "" for a piece with one style.
	 */
	@:keep public function wr_set(scale:Float, titleText:String, subText:String, search:String, counterText:String, rows:String, highlighted:Int,
			style:String, aboutText:String, hintText:String):Bool {
		scaleX = scaleY = scale;
		bg.graphics.clear();
		fade(0, 0, 900, 1080, 0x141a33, 0.94, 0.0, false);
		fade(0, 900, 1920, 180, 0x0a0d1a, 0.0, 0.75, true);

		place(title, X, 60, 760, 60, titleText);
		var found = search != null && search != "";
		place(sub, X, 122, W - 110, 34, found ? "Search: " + search + "_" : subText);
		place(counter, X + W - 120, 122, 120, 34, counterText);
		rect(X, 166, W, 2, 0xFFFFFF, 0.35);

		var lines = rows == null || rows == "" ? [] : rows.split("\n");
		var y = LIST_Y;
		for (i in 0...ROWS) {
			var on = i < lines.length;
			labels[i].visible = on;
			details[i].visible = on;
			if (!on) continue;
			var f = lines[i].split("\t");
			var hi = i == highlighted;
			if (hi) {
				rect(X, y, W, ROW_H - 4, 0xFFFFFF, 0.95);
			} else {
				rect(X, y + ROW_H - 3, W, 1, 0xFFFFFF, 0.22);
			}
			var color = hi ? 0x101420 : 0xFFFFFF;
			place(labels[i], X + 18, y + 12, W - 170, 40, f[0], color);
			place(details[i], X + W - 158, y + 17, 112, 34, f.length > 1 ? f[1] : "", hi ? 0x404a60 : 0xB8C2D8);
			if (f.length > 2 && f[2] == "1") {
				// A check mark: this is worn.
				bg.graphics.lineStyle(4, hi ? 0x1B6B3A : 0x7BE0A0);
				bg.graphics.moveTo(X + W - 34, y + 29);
				bg.graphics.lineTo(X + W - 26, y + 38);
				bg.graphics.lineTo(X + W - 12, y + 18);
				bg.graphics.lineStyle();
			}
			y += ROW_H;
		}
		if (lines.length == 0) {
			labels[0].visible = true;
			place(labels[0], X + 18, y + 12, W, 40, "Nothing found", 0xFFFFFF);
		}

		var hasStyle = style != null && style != "";
		styleHead.visible = hasStyle;
		styleName.visible = hasStyle;
		styleCount.visible = hasStyle;
		if (hasStyle) {
			var f = style.split("\t");
			var sy = LIST_Y + ROWS * ROW_H + 18;
			rect(X, sy, W, 104, 0x0a0d1a, 0.6);
			place(styleHead, X + 18, sy + 10, 200, 30, "Style");
			place(styleCount, X + W - 138, sy + 10, 120, 30, f.length > 1 ? f[1] : "");
			place(styleName, X + 18, sy + 48, W - 36, 42, "‹   " + f[0] + "   ›");
		}

		rect(X, 978, 1920 - 2 * X, 1, 0xFFFFFF, 0.3);
		place(about, X, 992, 900, 70, aboutText);
		place(hints, 1920 - X - 860, 1004, 860, 40, hintText);
		visible = true;
		return true;
	}

	@:keep public function wr_hide():Bool {
		visible = false;
		return true;
	}
}

class Screen {
	static function main() {
		var v = new View();
		var root:Dynamic = flash.Lib.current;
		root.addChild(v);
		root.wr_set = v.wr_set;
		root.wr_hide = v.wr_hide;
		#if preview
		v.wr_set(1, "GENITALS", "Body parts", "", "2/9", "Shape 1\t4 styles\t\nShape 2\t6 styles\t1\nShape 3\t\t", 1, "Natural\t2/6", "ID 00000000", "Enter  Keep     Backspace  Back");
		#end
	}
}
