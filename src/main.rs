#[derive(Clone, Copy, Debug)]
pub struct MultiVector { pub e: [f64; 16] }
impl MultiVector {
    pub fn new(e1: f64, e2: f64, e3: f64, e4: f64, scalar: f64) -> Self {
        let mut e = [0.0f64; 16]; e[0]=scalar; e[1]=e1; e[2]=e2; e[3]=e3; e[4]=e4; MultiVector { e }
    }
    pub fn geo_product(&self, o: &MultiVector) -> MultiVector {
        let mut e = [0.0f64; 16];
        for a in 0..16usize { let av=self.e[a]; if av==0.0 {continue;} for b in 0..16usize {
            let bv=o.e[b]; if bv==0.0 {continue;} let c=a^b; let sw=swaps(a,b);
            let sign=if sw%2==0 {1.0} else {-1.0}; e[c]+=sign*av*bv; } }
        MultiVector { e }
    }
    pub fn reverse(&self) -> MultiVector { let mut e=self.e; for i in 0..16usize { let k=(i as u32).count_ones() as i64; if (k*(k-1)/2)%2==1 { e[i]=-e[i]; } } MultiVector{e} }
    pub fn grade_project_scalar(&self)->f64 { self.e[0] }
}
fn swaps(a:usize,b:usize)->usize{let mut s=0;for i in 0..4usize{if (a>>i)&1==1{for j in 0..i{if (b>>j)&1==1{s+=1;}}}}s}
fn main(){
    let e1=MultiVector::new(1.,0.,0.,0.,0.);
    let e2=MultiVector::new(0.,1.,0.,0.,0.);
    let one_plus_e1=MultiVector::new(1.,0.,0.,0.,1.);
    println!("e1*e1 scalar        = {}  (expect 1)", e1.geo_product(&e1).grade_project_scalar());
    println!("(1+e1)^2 scalar     = {}  (expect 2)", {let g=one_plus_e1.geo_product(&one_plus_e1); g.grade_project_scalar()});
    println!("(1+e1)^2 e1 comp    = {}  (expect 2)", {let g=one_plus_e1.geo_product(&one_plus_e1); g.e[1]});
    println!("e1*e2 scalar        = {}  (expect 0)", e1.geo_product(&e2).grade_project_scalar());
    println!("e1*e2 e12 comp      = {}  (expect 1)", e1.geo_product(&e2).e[3]);
    println!("e2*e1 e12 comp      = {}  (expect -1)", e2.geo_product(&e1).e[3]);
    let mut e12=[0.0f64;16]; e12[3]=1.0; let r=MultiVector{e:e12}.reverse();
    println!("reverse(e12) e12    = {}  (expect -1)", r.e[3]);
    let mut e123=[0.0f64;16]; e123[7]=1.0; let r3=MultiVector{e:e123}.reverse();
    println!("reverse(e123) e123  = {}  (expect -1)", r3.e[7]);
}
