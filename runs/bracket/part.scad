// x3d.cad: OpenSCAD re-expression of bracket (tape sha256 fc32ee819087c362)
// EMITTED, NOT EVALUATED: OpenSCAD is not installed on the machine that wrote this (grade L).
// Source frame: Z-up, millimetres. Each module is one tape op; part_id() names survive as echo records.
$fn = 64;

SURFACE_Z_s2_boss = 6.000;  // where the kernel stood the boss

module part_bracket() {
  difference() {
    difference() {
    difference() {
    difference() {
    difference() {
    union() {
    /* s1_base */ rotate([90,0,0]) translate([0,0,-40]) linear_extrude(40) polygon([[0,0],[80,0],[80,6],[6,6],[6,50],[0,50]]);
    /* s2_boss */ translate([30,32,0]) cylinder(r=4.5, h=SURFACE_Z_s2_boss+5);
  }
    /* s3_hole_a */ translate([22,20,-1]) cylinder(r=2, h=1000);
  }
    /* s4_hole_b */ translate([58,20,-1]) cylinder(r=2, h=1000);
  }
    /* s5_cross */ translate([-1,20,30]) rotate([0,90,0]) cylinder(r=1.6, h=8);
  }
    /* s6_chamfer chamfer leg 2 x 40: tool prism at nose [80.0, 20.0, 6.0] */
  }
    /* s7_slot */ translate([40,20,-1]) hull() { translate([-9,0,0]) cylinder(r=2.5,h=1000); translate([9,0,0]) cylinder(r=2.5,h=1000); }
  }
}

echo(str("X3D_META:", "{\"part\":\"bracket\",\"tape\":\"fc32ee819087c362\"}"));
part_bracket();
