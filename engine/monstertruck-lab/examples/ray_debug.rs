use monstertruck_lab::{parts};
use monstertruck::meshing::prelude::*;
fn main(){
    let l = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let mesh = l.triangulation(0.05).to_polygon();
    let pos = mesh.positions();
    println!("tris {}", mesh.face_iter().count());
    for f in mesh.face_iter() {
        let pts: Vec<_> = f.iter().map(|v| pos[v.pos]).collect();
        println!("  face[{}] z: {:?}  zs {:?}", f.len(),
            pts.iter().map(|p| (p.x.round() as i64, p.y.round() as i64)).collect::<Vec<_>>(),
            pts.iter().map(|p| (p.z*100.0).round()/100.0).collect::<Vec<_>>());
    }
    // one ray at x=40,y=20
    let (x,y)=(40.0,20.0);
    let mut hits = vec![];
    for f in mesh.face_iter() {
        let pts: Vec<_> = f.iter().map(|v| pos[v.pos]).collect();
        for k in 1..pts.len()-1 {
            let (a,b,c)=(pts[0],pts[k],pts[k+1]);
            let d=(b.y-c.y)*(a.x-c.x)+(c.x-b.x)*(a.y-c.y);
            if d.abs()<1e-15 {continue}
            let l0=((b.y-c.y)*(x-c.x)+(c.x-b.x)*(y-c.y))/d;
            let l1=((c.y-a.y)*(x-c.x)+(a.x-c.x)*(y-c.y))/d;
            let l2=1.0-l0-l1;
            if l0<0.0||l1<0.0||l2<0.0 {continue}
            hits.push(l0*a.z+l1*b.z+l2*c.z);
        }
    }
    hits.sort_by(|a,b| a.partial_cmp(b).unwrap());
    println!("ray({x},{y}) crossings: {:?}", hits);
}
