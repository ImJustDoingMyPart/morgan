//! El campo de la contraseña. Reserva fija: nunca se realoca, así que no quedan copias viejas
//! en memoria liberada; al vaciarse se pisa con ceros. No hay selección ni portapapeles: lo
//! único que entra es lo que se tipea.

use std::ptr;
use std::sync::atomic::{Ordering, compiler_fence};

/// Lo que es un carácter de la clave, para el color con que se muestra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Letra,
    Numero,
    Simbolo,
}

impl Clase {
    pub fn de(c: char) -> Self {
        if c.is_alphabetic() {
            Clase::Letra
        } else if c.is_numeric() {
            Clase::Numero
        } else {
            Clase::Simbolo
        }
    }
}

/// Bytes que se pisan con ceros al soltarse: la contraseña, en camino al que la verifica.
pub struct Secreto(Vec<u8>);

impl Secreto {
    pub fn new(texto: String) -> Self {
        Secreto(texto.into_bytes())
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for Secreto {
    fn drop(&mut self) {
        borrar(&mut self.0);
    }
}

/// Pisa con ceros todo lo reservado, no solo lo usado: una escritura volátil por byte, que
/// el compilador no puede sacar aunque nadie lea después.
pub fn borrar(v: &mut Vec<u8>) {
    let cap = v.capacity();
    let p = v.as_mut_ptr();
    for i in 0..cap {
        // SAFETY: `i < capacity`, dentro de la reserva del Vec.
        unsafe { ptr::write_volatile(p.add(i), 0) };
    }
    compiler_fence(Ordering::SeqCst);
    v.clear();
}

/// Bytes; una contraseña más larga no entra (GTK tampoco tiene límite útil más allá).
const RESERVA: usize = 1024;

pub struct Clave {
    texto: String,
    /// En caracteres.
    n: usize,
    /// Dónde se escribe: cuántos caracteres quedan a la izquierda del cursor (de 0 a `n`).
    pos: usize,
}

impl Clave {
    pub fn new() -> Self {
        Clave {
            texto: String::with_capacity(RESERVA),
            n: 0,
            pos: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.n
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Lleva el cursor a `pos`, sin pasarse del final. Devuelve si se movió.
    pub fn mover(&mut self, pos: usize) -> bool {
        let pos = pos.min(self.n);
        std::mem::replace(&mut self.pos, pos) != pos
    }

    /// El byte donde empieza el carácter `i` (el largo, si es el final).
    fn byte(&self, i: usize) -> usize {
        self.texto
            .char_indices()
            .nth(i)
            .map_or(self.texto.len(), |(b, _)| b)
    }

    /// Agrega donde está el cursor lo que salió de una tecla (ya compuesto: una tilde, una ñ). Lo que no es
    /// imprimible no entra. Devuelve si cambió.
    pub fn agregar(&mut self, s: &str) -> bool {
        if s.is_empty() || s.chars().any(char::is_control) {
            return false;
        }
        if self.texto.len() + s.len() > self.texto.capacity() {
            return false;
        }
        let en = self.byte(self.pos);
        self.texto.insert_str(en, s);
        let nuevos = s.chars().count();
        self.n += nuevos;
        self.pos += nuevos;
        true
    }

    /// Borra el carácter de la izquierda del cursor (Retroceso).
    pub fn borrar_anterior(&mut self) -> bool {
        if self.pos == 0 {
            return false;
        }
        self.pos -= 1;
        self.borrar_siguiente()
    }

    /// Borra el carácter de la derecha del cursor (Suprimir).
    pub fn borrar_siguiente(&mut self) -> bool {
        if self.pos >= self.n {
            return false;
        }
        let c = self.texto.remove(self.byte(self.pos));
        // Lo de la derecha se corrió: los bytes que quedaron fuera siguen en la reserva y se
        // pisan.
        let fin = self.texto.len();
        // SAFETY: se escribe en la reserva del String, más allá de su largo; sigue siendo UTF-8
        // válido porque esos bytes no son parte del texto.
        unsafe {
            let p = self.texto.as_mut_vec().as_mut_ptr();
            for i in fin..fin + c.len_utf8() {
                ptr::write_volatile(p.add(i), 0);
            }
        }
        compiler_fence(Ordering::SeqCst);
        self.n -= 1;
        true
    }

    pub fn vaciar(&mut self) {
        // SAFETY: igual que arriba; se pisa toda la reserva y queda vacío.
        unsafe {
            let v = self.texto.as_mut_vec();
            let p = v.as_mut_ptr();
            for i in 0..v.capacity() {
                ptr::write_volatile(p.add(i), 0);
            }
            v.set_len(0);
        }
        compiler_fence(Ordering::SeqCst);
        self.n = 0;
        self.pos = 0;
    }

    /// Una copia para mostrarla mientras el ojo está abierto. Se pisa con ceros al soltarse,
    /// como cualquier `Secreto`.
    pub fn copia(&self) -> Secreto {
        Secreto::new(self.texto.clone())
    }

    /// Se la lleva para verificarla, sin copiarla: el `Secreto` se pisa al soltarse. El campo queda
    /// con una reserva nueva.
    pub fn tomar(&mut self) -> Secreto {
        self.n = 0;
        self.pos = 0;
        Secreto::new(std::mem::replace(
            &mut self.texto,
            String::with_capacity(RESERVA),
        ))
    }
}

impl Default for Clave {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Clave {
    fn drop(&mut self) {
        self.vaciar();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_clases_separan_letras_numeros_y_simbolos() {
        let clases: Vec<Clase> = "aÑ7!_ 9é".chars().map(Clase::de).collect();
        use Clase::*;
        assert_eq!(clases, [Letra, Letra, Numero, Simbolo, Simbolo, Simbolo, Numero, Letra]);
    }

    #[test]
    fn la_copia_es_aparte_y_se_pisa_sola() {
        let mut c = Clave::new();
        c.agregar("hola");
        let copia = c.copia();
        assert_eq!(copia.bytes(), b"hola");
        c.vaciar();
        assert_eq!(copia.bytes(), b"hola", "la copia no depende del campo");
    }

    #[test]
    fn cuenta_caracteres_no_bytes_y_rechaza_controles() {
        let mut c = Clave::new();
        assert!(c.agregar("ñ"));
        assert!(c.agregar("á"));
        assert!(!c.agregar("\r"));
        assert!(!c.agregar("\u{1b}"));
        assert_eq!(c.len(), 2);
        assert!(c.borrar_anterior());
        assert_eq!(c.len(), 1);
        assert_eq!(c.texto, "ñ");
    }

    #[test]
    fn se_escribe_y_se_borra_donde_esta_el_cursor() {
        let mut c = Clave::new();
        c.agregar("año");
        assert_eq!(c.pos(), 3);
        assert!(c.mover(2));
        c.agregar("dé");
        assert_eq!((c.texto.as_str(), c.pos(), c.len()), ("añdéo", 4, 5));
        assert!(c.borrar_anterior());
        assert_eq!((c.texto.as_str(), c.pos()), ("añdo", 3));
        c.mover(1);
        assert!(c.borrar_siguiente());
        assert_eq!((c.texto.as_str(), c.pos(), c.len()), ("ado", 1, 3));
        c.mover(0);
        assert!(!c.borrar_anterior());
        assert!(c.mover(99) && c.pos() == 3 && !c.mover(3));
        assert!(!c.borrar_siguiente());
        assert_eq!(c.tomar().bytes(), b"ado");
        assert_eq!(c.pos(), 0);
    }

    #[test]
    fn borrar_del_medio_no_deja_restos_en_la_reserva() {
        let mut c = Clave::new();
        c.agregar("año7");
        c.mover(1);
        c.borrar_siguiente();
        let p = c.texto.as_ptr();
        // SAFETY: lectura dentro de la reserva del String, ya escrita.
        let bytes = unsafe { std::slice::from_raw_parts(p, 5) };
        assert_eq!(bytes, b"ao7\0\0");
    }

    #[test]
    fn no_pasa_de_la_reserva() {
        let mut c = Clave::new();
        let cap = c.texto.capacity();
        while c.agregar("x") {}
        assert_eq!(c.texto.len(), cap);
        assert_eq!(c.texto.capacity(), cap, "no se realocó");
    }

    #[test]
    fn vaciar_pisa_la_reserva() {
        let mut c = Clave::new();
        c.agregar("secreto");
        c.vaciar();
        let p = c.texto.as_ptr();
        // SAFETY: lectura dentro de la reserva del String.
        let bytes = unsafe { std::slice::from_raw_parts(p, 7) };
        assert_eq!(bytes, [0; 7]);
        assert!(c.is_empty());
    }
}
