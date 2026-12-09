// La estela del cursor, de morgan para Umbriel. La escribe morgan (umbriel_cfg.rs): no editar a
// mano.
//
// Un rastro difuminado que nace en accent_secondary, en la cola, y llega a accent_primary en la
// punta, como el degradé del borde de las ventanas. Casi no se ve con el mouse lento y crece en
// ancho e intensidad cuando se lo tira rápido, para no molestar al apuntar con precisión.
//
// Umbriel entrega hasta 8 muestras de los últimos 300 ms, de la más vieja a la más nueva; cada
// una es (x, y en uv, edad en segundos, reservado). Entre cada par de muestras se dibuja una
// curva de Hermite (la forma de Catmull-Rom) que pasa por las dos y toma su dirección de las
// vecinas, para que un giro rápido salga redondo y no como un polígono. Cada pedacito de curva
// se pinta con una gaussiana y entre pedacitos gana el más intenso.

const float VIDA = 0.3;       // s, lo que dura una muestra
const float ANCHO_MIN = 1.0;  // px lógicos, en la cola
const float ANCHO_MAX = 7.0;  // px lógicos, en la punta y con el mouse rápido
const float LENTO = 250.0;    // px/s: por debajo, la estela no se ve
const float RAPIDO = 1500.0;  // px/s: desde acá, la estela está entera
const float OPACIDAD = 0.85;

// Cuánto de la estela se muestra según la velocidad del tramo.
float por_velocidad(float px_por_s) {
  return smoothstep(LENTO, RAPIDO, px_por_s);
}

// La tangente de una muestra a partir de sus vecinas, en px por tramo. Un salto grande (un
// warp del puntero) parece una velocidad enorme: se acota para que la curva no haga un lazo.
vec2 tangente(vec2 desde, vec2 hasta, float dt_vecinas, float dt_tramo, float tope) {
  vec2 m = (hasta - desde) * dt_tramo / max(dt_vecinas, 0.001);
  return m * min(1.0, tope / max(length(m), 0.001));
}

// La curva de p1 a p2; p0 y p3 son sus vecinas (repetidas en los extremos).
void tramo(vec2 uv, vec4 p0, vec4 p1, vec4 p2, vec4 p3, inout float cobertura, inout float vida_max) {
  vec2 aqui = uv * umbriel_size;
  vec2 a = p1.xy * umbriel_size;
  vec2 b = p2.xy * umbriel_size;
  vec2 d = b - a;
  float dt = max(p1.z - p2.z, 0.001);
  float fuerza = por_velocidad(length(d) / dt);
  if (fuerza <= 0.0) {
    return;
  }
  float tope = 1.5 * length(d);
  vec2 m0 = tangente(p0.xy * umbriel_size, b, p0.z - p2.z, dt, tope);
  vec2 m1 = tangente(a, p3.xy * umbriel_size, p1.z - p3.z, dt, tope);
  // La curva se aparta de la cuerda a lo sumo 4/27 de lo que cada tangente se aparta de ella.
  float comba = (4.0 / 27.0) * (length(m0 - d) + length(m1 - d));
  vec2 rel = aqui - a;
  float t = clamp(dot(rel, d) / max(dot(d, d), 0.001), 0.0, 1.0);
  if (length(rel - d * t) > comba + 3.0 * ANCHO_MAX) {
    return;
  }
  vec2 previo = a;
  for (int j = 1; j <= 6; ++j) {
    float s = float(j) / 6.0;
    float s2 = s * s;
    float s3 = s2 * s;
    vec2 punto = (2.0 * s3 - 3.0 * s2 + 1.0) * a + (s3 - 2.0 * s2 + s) * m0 +
                 (3.0 * s2 - 2.0 * s3) * b + (s3 - s2) * m1;
    vec2 pieza = punto - previo;
    vec2 r = aqui - previo;
    float u = clamp(dot(r, pieza) / max(dot(pieza, pieza), 0.001), 0.0, 1.0);
    float edad = mix(p1.z, p2.z, (float(j) - 1.0 + u) / 6.0);
    float vida = clamp(1.0 - edad / VIDA, 0.0, 1.0);
    float ancho = mix(ANCHO_MIN, ANCHO_MAX, vida) * mix(0.5, 1.0, fuerza);
    float dist = length(r - pieza * u);
    float brillo = exp(-dist * dist / (ancho * ancho)) * vida * vida * fuerza;
    if (brillo > cobertura) {
      cobertura = brillo;
      vida_max = vida;
    }
    previo = punto;
  }
}

vec4 cursor(vec2 uv) {
  vec4 fondo = umbriel_sample(uv);
  float cobertura = 0.0;
  float vida = 0.0;
  // Ventana deslizante sobre las muestras: p0..p3 son k-3..k, repetidas en el extremo viejo.
  vec4 p0 = vec4(0.0);
  vec4 p1 = p0;
  vec4 p2 = p0;
  vec4 p3 = p0;
  for (int k = 0; k < 8; ++k) {
    if (k < umbriel_pointer_count) {
      vec4 nueva = umbriel_pointer_history[k];
      if (k == 0) {
        p1 = nueva;
        p2 = nueva;
        p3 = nueva;
      }
      p0 = p1;
      p1 = p2;
      p2 = p3;
      p3 = nueva;
      if (k >= 2) {
        tramo(uv, p0, p1, p2, p3, cobertura, vida);
      }
    }
  }
  // El último tramo no tiene vecina más nueva.
  if (umbriel_pointer_count >= 2) {
    tramo(uv, p1, p2, p3, p3, cobertura, vida);
  }
  if (cobertura <= 0.0) {
    return fondo;
  }
  // La cola en el secundario, la punta en el primario.
  vec3 color = mix(umbriel_palette_at(0.25).rgb, umbriel_palette_at(0.0).rgb, vida);
  return mix(fondo, vec4(color, 1.0), cobertura * OPACIDAD);
}
