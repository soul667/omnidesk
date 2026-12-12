;; External hot-loaded WebAssembly plugin (`plugins/edge_spotlight.wat`)
;; Automatically loaded by `omnidesk-wasm` at startup without recompiling Rust!
;; Boosts 4:4:4 lossless priority on the bottom terminal/dock strip of each screen.
(module
  (import "omnidesk" "add_ai_roi" (func $add_ai_roi (param i32 i32 i32 i32)))
  (func (export "on_frame")
    (param $mon_x i32) (param $mon_y i32) (param $w i32) (param $h i32)
    (param $cur_x i32) (param $cur_y i32) (param $box_w i32) (param $box_h i32)
    (local $strip_y i32)
    (if (i32.gt_s (local.get $h) (i32.const 128))
      (then
        (local.set $strip_y (i32.sub (local.get $h) (i32.const 96)))
        (call $add_ai_roi (i32.const 0) (local.get $strip_y) (local.get $w) (i32.const 96))
      )
    )
  )
)
