;; External hot-loaded WebAssembly plugin (`plugins/center_code_roi.wat`)
;; Locks the central 60% coding/reading viewport to 4:4:4 crisp priority even on weak networks.
(module
  (import "omnidesk" "add_ai_roi" (func $add_ai_roi (param i32 i32 i32 i32)))
  (func (export "on_frame")
    (param $mon_x i32) (param $mon_y i32) (param $w i32) (param $h i32)
    (param $cur_x i32) (param $cur_y i32) (param $box_w i32) (param $box_h i32)
    (local $rx i32) (local $ry i32) (local $rw i32) (local $rh i32)
    (if (i32.and (i32.gt_s (local.get $w) (i32.const 320)) (i32.gt_s (local.get $h) (i32.const 240)))
      (then
        (local.set $rx (i32.div_s (local.get $w) (i32.const 5)))
        (local.set $ry (i32.div_s (local.get $h) (i32.const 6)))
        (local.set $rw (i32.div_s (i32.mul (local.get $w) (i32.const 3)) (i32.const 5)))
        (local.set $rh (i32.div_s (i32.mul (local.get $h) (i32.const 2)) (i32.const 3)))
        (call $add_ai_roi (local.get $rx) (local.get $ry) (local.get $rw) (local.get $rh))
      )
    )
  )
)
