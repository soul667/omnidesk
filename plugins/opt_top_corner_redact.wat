;; Optional hot-loaded WebAssembly plugin (`plugins/opt_top_corner_redact.wat`)
;; Disabled by default (`opt_` prefix); when enabled, blurs/redacts top-right desktop notification popups.
(module
  (import "omnidesk" "redact_rect" (func $redact_rect (param i32 i32 i32 i32 i32)))
  (func (export "on_frame")
    (param $mon_x i32) (param $mon_y i32) (param $w i32) (param $h i32)
    (param $p4 i32) (param $p5 i32) (param $p6 i32) (param $p7 i32)
    (local $rx i32)
    (if (i32.gt_s (local.get $w) (i32.const 480))
      (then
        (local.set $rx (i32.sub (local.get $w) (i32.const 420)))
        (call $redact_rect (local.get $rx) (i32.const 28) (i32.const 400) (i32.const 132) (i32.const 16))
      )
    )
  )
)
