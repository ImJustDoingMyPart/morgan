// La estela del cursor, de morgan para Umbriel. La escribe morgan (umbriel_cfg.rs): no editar a
// mano.
//
// Un rastro difuminado que nace en accent_secondary, en la cola, y llega a accent_primary en la
// punta, como el degradé del borde de las ventanas. Casi no se ve con el mouse lento y crece en
// ancho e intensidad cuando se lo tira rápido, para no molestar al apuntar con precisión.
//
// Umbriel entrega hasta 8 muestras de los últimos 300 ms, de la más vieja a la más nueva; cada
// una es (x, y en uv, edad en segundos, reservado). Cada tramo entre dos muestras se pinta con
// una gaussiana a lo largo del segmento, y entre tramos gana el más intenso.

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

void tramo(vec2 uv, vec4 vieja, vec4 nueva, inout float cobertura, inout float vida_max) {
  vec2 aqui = uv * umbriel_size;
  vec2 a = vieja.xy * umbriel_size;
  vec2 b = nueva.xy * umbriel_size;
  vec2 d = b - a;
  float largo2 = dot(d, d);
  float dt = max(vieja.z - nueva.z, 0.001);
  float fuerza = por_velocidad(sqrt(largo2) / dt);
  if (fuerza <= 0.0) {
    return;
  }
  float u = clamp(dot(aqui - a, d) / max(largo2, 0.001), 0.0, 1.0);
  float edad = mix(vieja.z, nueva.z, u);
  float vida = clamp(1.0 - edad / VIDA, 0.0, 1.0);
  float ancho = mix(ANCHO_MIN, ANCHO_MAX, vida) * mix(0.5, 1.0, fuerza);
  float dist = length(aqui - (a + d * u));
  float brillo = exp(-dist * dist / (ancho * ancho)) * vida * vida * fuerza;
  if (brillo > cobertura) {
    cobertura = brillo;
    vida_max = vida;
  }
}

vec4 cursor(vec2 uv) {
  vec4 fondo = umbriel_sample(uv);
  float cobertura = 0.0;
  float vida = 0.0;
  for (int k = 0; k < 7; ++k) {
    if (k + 1 < umbriel_pointer_count) {
      tramo(uv, umbriel_pointer_history[k], umbriel_pointer_history[k + 1], cobertura, vida);
    }
  }
  if (cobertura <= 0.0) {
    return fondo;
  }
  // La cola en el secundario, la punta en el primario.
  vec3 color = mix(umbriel_palette_at(0.25).rgb, umbriel_palette_at(0.0).rgb, vida);
  return mix(fondo, vec4(color, 1.0), cobertura * OPACIDAD);
}
