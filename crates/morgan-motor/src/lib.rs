//! El motor de dibujo de morgan, sin toolkit: wgpu y vello_gpu para pintar, parley para el texto.
//! Lo comparten las superficies que ya dejaron GTK (`PLAN.md`, "Motor propio").

pub mod color;
pub mod curva;
pub mod dibujante;
mod emoji;
pub mod escena;
pub mod forma;
pub mod gpu;
pub mod texto;

pub use escena::Scene;
pub(crate) use glifo::Glyph;
pub use parley;
pub use vello_gpu::{kurbo, peniko};
pub use wgpu;

#[cfg(test)]
mod pruebas {
    use std::path::Path;

    /// Las líneas de `carpeta` que nombran a vello o a vello_gpu fuera de un comentario.
    fn nombran_a_vello(carpeta: &Path, malos: &mut Vec<String>) {
        for entrada in std::fs::read_dir(carpeta).unwrap() {
            let p = entrada.unwrap().path();
            if p.is_dir() {
                nombran_a_vello(&p, malos);
                continue;
            }
            if p.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            for (i, linea) in std::fs::read_to_string(&p).unwrap().lines().enumerate() {
                let codigo = linea.split("//").next().unwrap_or("");
                if ["vello::", "vello_gpu", "use vello", "crate vello"]
                    .iter()
                    .any(|n| codigo.contains(n))
                {
                    malos.push(format!("{}:{}", p.display(), i + 1));
                }
            }
        }
    }

    /// Cambiar de renderer es cambiar este crate y ningún otro: los demás toman `Scene`,
    /// `kurbo`, `peniko` y `wgpu` de acá.
    #[test]
    fn solo_el_motor_nombra_a_vello() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut malos = Vec::new();
        for c in std::fs::read_dir(crates).unwrap() {
            let c = c.unwrap().path();
            if c.ends_with("morgan-motor") {
                continue;
            }
            nombran_a_vello(&c.join("src"), &mut malos);
            let toml = c.join("Cargo.toml");
            if std::fs::read_to_string(&toml)
                .unwrap()
                .lines()
                .any(|l| l.starts_with("vello"))
            {
                malos.push(toml.display().to_string());
            }
        }
        assert!(malos.is_empty(), "nombran a vello: {malos:#?}");
    }
}
