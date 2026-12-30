use vde_core::Secret;
use vde_vault::*;
fn main() {
    let mut line = Line::here().unwrap();
    let a: Vec<String> = std::env::args().collect();
    let r = match a[1].as_str() {
        "open" => {
            let Reply::Stands(s) = line.asks(&Request::Stands).unwrap() else {
                panic!()
            };
            let key = s.recipe.makes(&Secret::of(&a[2])).unwrap();
            line.asks(&Request::Opens {
                recipe: s.recipe,
                key,
                is_checked: true,
            })
        }
        "lock" => line.asks(&Request::ScreenIsLocked),
        "close" => line.asks(&Request::Closes),
        "list" => line.asks(&Request::Lists),
        _ => line.asks(&Request::Stands),
    };
    println!("{:#?}", r.unwrap());
}
