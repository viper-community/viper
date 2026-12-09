// Enemy Marker Scaleform Overhead Overlay (AS3, pure axis-aligned drawRect).
//
// 100% D3D12-safe Scaleform design matching VIper's verified Menu.hx / manual-transmission primitives:
//   - ONLY axis-aligned filled drawRect quads (ZERO drawRoundRect, ZERO lineStyle / hairlines)
//   - ZERO graphics.clear() or mesh re-tessellation after construction
//   - Pre-allocated pool of 48 marker Sprites created once in new()
//   - Per-frame updates touch ONLY .x, .y, .scaleX, .scaleY, and .visible
//
// Build: ./build.sh (needs Haxe 4 + python3); outputs markers.gfx.

import flash.display.Shape;
import flash.display.Sprite;

class MarkerSlot {
	public var root:Sprite;
	public var variants:Array<Shape>;
	public var activeKind:Int = -1;
	public var shown:Bool = false;

	public function new() {
		root = new Sprite();
		root.visible = false;
		variants = [
			makeChevron(0xFF2828, 0xFF948C), // 0: Hostile (Red)
			makeChevron(0x2B95FF, 0x99D2FF), // 1: Cop / LEO (Blue)
			makeChevron(0xFFB020, 0xFFE58F), // 2: Gang (Amber/Orange)
			makeChevron(0xF446C8, 0xFFACEA), // 3: Dog / K9 (Pink/Magenta)
		];
		for (v in variants) {
			v.visible = false;
			root.addChild(v);
		}
	}

	static function fillRect(s:Shape, x:Float, y:Float, w:Float, h:Float, color:Int, alpha:Float) {
		s.graphics.beginFill(color, alpha);
		s.graphics.drawRect(x, y, w, h);
		s.graphics.endFill();
	}

	// Crisp downward-pointing tactical chevron/diamond with dark border, built strictly from
	// axis-aligned drawRect quads. Tip sits at (0, 0) pointing directly at the target's head.
	static function makeChevron(mainColor:Int, hiColor:Int):Shape {
		var s = new Shape();
		// Dark outer border quads (alpha 0.90)
		fillRect(s, -11, -21, 22, 6, 0x090B0F, 0.90);
		fillRect(s, -9, -15, 18, 4, 0x090B0F, 0.90);
		fillRect(s, -7, -11, 14, 4, 0x090B0F, 0.90);
		fillRect(s, -5, -7, 10, 4, 0x090B0F, 0.90);
		fillRect(s, -3, -3, 6, 5, 0x090B0F, 0.90);

		// Colored stepped tactical chevron body (alpha 0.96)
		fillRect(s, -9, -19, 18, 4, mainColor, 0.96);
		fillRect(s, -7, -15, 14, 4, mainColor, 0.96);
		fillRect(s, -5, -11, 10, 4, mainColor, 0.96);
		fillRect(s, -3, -7, 6, 4, mainColor, 0.96);
		fillRect(s, -1, -3, 2, 3, mainColor, 0.96);

		// Top specular highlight bar for high contrast against bright skies/lights
		fillRect(s, -6, -18, 12, 2, hiColor, 0.90);
		fillRect(s, -3, -14, 6, 2, hiColor, 0.55);
		return s;
	}

	public function show(kind:Int, sx:Float, sy:Float, sc:Float) {
		var k = kind;
		if (k < 0 || k >= variants.length) k = 0;

		if (activeKind != k) {
			if (activeKind >= 0 && activeKind < variants.length) {
				variants[activeKind].visible = false;
			}
			variants[k].visible = true;
			activeKind = k;
		}
		root.x = sx;
		root.y = sy;
		root.scaleX = sc;
		root.scaleY = sc;
		if (!shown) {
			root.visible = true;
			shown = true;
		}
	}

	public function hide() {
		if (shown) {
			root.visible = false;
			shown = false;
		}
	}
}

class MarkerOverlay extends Sprite {
	static inline var MAX_MARKERS = 48;

	var container:Sprite;
	var pool:Array<MarkerSlot>;
	var activeCount:Int = 0;

	public function new() {
		super();
		container = new Sprite();
		container.visible = false;
		addChild(container);

		pool = [];
		for (_ in 0...MAX_MARKERS) {
			var slot = new MarkerSlot();
			pool.push(slot);
			container.addChild(slot.root);
		}
	}

	/**
	 * Updates all visible overhead markers in one call.
	 * Format: "kind,x,y,scalePct;kind,x,y,scalePct;..." (up to 48 entries).
	 * Empty string hides all markers.
	 */
	@:keep public function setFrame(data:String):Bool {
		var used = 0;
		if (data != null && data.length > 0) {
			var entries = data.split(";");
			var n = entries.length;
			if (n > MAX_MARKERS) n = MAX_MARKERS;
			for (i in 0...n) {
				var e = entries[i];
				if (e.length == 0) continue;
				var parts = e.split(",");
				if (parts.length < 4) continue;
				var kind = Std.parseInt(parts[0]);
				var sx = Std.parseFloat(parts[1]);
				var sy = Std.parseFloat(parts[2]);
				var scPct = Std.parseFloat(parts[3]);
				if (kind == null || !Math.isFinite(sx) || !Math.isFinite(sy) || !Math.isFinite(scPct)) {
					continue;
				}
				if (scPct < 30.0) scPct = 30.0;
				if (scPct > 300.0) scPct = 300.0;
				pool[used].show(kind, sx, sy, scPct * 0.01);
				used++;
				if (used >= MAX_MARKERS) break;
			}
		}

		var prev = activeCount;
		if (prev > MAX_MARKERS) prev = MAX_MARKERS;
		for (j in used...prev) {
			pool[j].hide();
		}
		activeCount = used;
		return true;
	}

	@:keep public function clear():Bool {
		for (i in 0...activeCount) {
			pool[i].hide();
		}
		activeCount = 0;
		return true;
	}

	@:keep public function setVisible(on:Bool):Bool {
		container.visible = on;
		if (!on) {
			clear();
		}
		return true;
	}
}

class Main {
	static function main() {
		var overlay = new MarkerOverlay();
		var root:Dynamic = flash.Lib.current;
		root.addChild(overlay);
		root.setFrame = overlay.setFrame;
		root.setVisible = overlay.setVisible;
		root.clear = overlay.clear;
	}
}
