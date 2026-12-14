// x3d.cad: OpenSCAD re-expression of plate (tape sha256 cbef14e96c607b1d)
// EMITTED, NOT EVALUATED: OpenSCAD is not installed on the machine that wrote this (grade L).
// Source frame: Z-up, millimetres. Each module is one tape op; part_id() names survive as echo records.
$fn = 64;

SURFACE_Z_b2_boss = 8.000;  // where the kernel stood the boss

module part_plate() {
  difference() {
    difference() {
    union() {
    /* b1_plate */ translate([0,0,0]) cube([80,40,8]);
    /* b2_boss */ translate([60,20,0]) cylinder(r=4.5, h=SURFACE_Z_b2_boss+6);
  }
    /* b3_hole */ translate([20,13,-1]) cylinder(r=2, h=1000);
  }
    /* b4_hole */ translate([20,27,-1]) cylinder(r=2, h=1000);
  }
}

echo(str("X3D_META:", "{\"part\":\"plate\",\"tape\":\"cbef14e96c607b1d\"}"));
part_plate();
