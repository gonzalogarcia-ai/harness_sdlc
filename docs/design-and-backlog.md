# PR Preflight — diseño técnico y backlog

> Documento vivo. Primera versión: 24 de diciembre de 2026.
> Estado: MVP implementado en Rust (CLI, reglas, informe, cliente de GitHub,
> context pack LLM, evaluación con fixtures sintéticos, Action, CI y release).
> Pendiente de datos reales: dataset anotado de 20-30 PRs, ajuste con esa
> evaluación y piloto en el trabajo.
> Proyecto personal de aprendizaje y portfolio, pensado para probarlo después en el trabajo y, si aporta valor, trasladarlo al equipo.

## 1. Resumen

**PR Preflight** es una herramienta que deja un pull request listo para revisar antes de que un humano lo mire. No sustituye al reviewer ni comenta cada línea: prepara el contexto, aplica checks deterministas que el proyecto no suele tener y señala riesgos con evidencia.

El problema que ataca es concreto:

- los reviewers tardan en mirar los PRs;
- los PRs son grandes y mezclan cambios;
- falta contexto para empezar a revisar;
- la documentación queda desactualizada;
- hay pocos checks automáticos más allá de los del propio proyecto.

El entorno objetivo inicial es **GitHub**. El tiempo disponible es de **2-3 horas semanales**, así que el alcance se corta en incrementos semanales demostrables.

### Decisión de stack

El proyecto se implementa **principalmente en Rust**. No hay Python en la implementación:

- CLI y núcleo determinista en Rust;
- cliente de GitHub en Rust;
- integración con el LLM en Rust, tras una interfaz propia;
- harness de evaluación y fixtures en Rust;
- la GitHub Action es YAML declarativo que descarga y ejecuta el binario;
- React queda fuera del MVP. Si más adelante hace falta una demo web o un panel, será una capa opcional y no el núcleo.

Python, React y Terraform aparecen en el diseño solo como **código analizado** por las reglas, porque son las tecnologías con las que trabaja el autor. No son dependencias del proyecto.

## 2. Objetivos y no objetivos

### Objetivos del MVP

1. Instalarse en un repo de GitHub en menos de diez minutos.
2. Publicar **un único comentario resumen** por PR, que se actualiza en cada push en lugar de acumular comentarios.
3. Explicar el PR por intención y riesgo, con un orden de lectura sugerido.
4. Detectar PRs grandes o con alcance mezclado y proponer cómo dividirlos.
5. Aplicar checks deterministas configurables: documentación, changelog, tests asociados y riesgos de Terraform.
6. Funcionar en modo lectura sobre el código: nunca modifica ramas, nunca aprueba, nunca hace merge.
7. Ser medible: tiempo hasta la primera revisión, idas y vueltas, tamaño de PR y falsos positivos de las reglas.

### No objetivos de la primera versión

- Revisión automática línea a línea al estilo de un bot de code review genérico.
- Corrección automática de código o de documentación.
- Auto-aprobación o auto-merge.
- Soporte para GitLab, Bitbucket o Azure DevOps.
- Dashboard web, cuentas de usuario o multi-tenancy.
- Enrutado automático de reviewers y avisos de PRs estancados. Eso requiere una GitHub App y llega después de validar el comentario resumen.
- Ejecutar código del repositorio analizado. PR Preflight lee diffs; no corre tests ni scripts del repo.

## 3. Principios de diseño

1. **Determinista primero, LLM después.** Todo lo que se pueda comprobar con reglas se comprueba con reglas. El LLM solo resume, agrupa y ordena; no decide si algo pasa o falla.
2. **Evidencia siempre.** Cada aviso cita archivos concretos del diff. Un riesgo sin archivo que lo respalde no se publica.
3. **Un solo comentario, poco ruido.** Comentario resumen actualizable, severidades claras y supresión fácil por configuración o etiqueta.
4. **Permisos mínimos.** El token solo necesita leer el contenido y escribir el comentario y las etiquetas del PR.
5. **El diff es contenido no confiable.** Puede contener prompt injection, secretos o texto engañoso. Se trata como datos, nunca como instrucciones, y se redacta antes de salir hacia un LLM.
6. **Sin dependencia de un proveedor de LLM.** Interfaz propia con un cliente HTTP compatible con la API de OpenAI como primera implementación y un mock para tests.
7. **Aprender Rust sin ahogarse.** Un solo crate con módulos bien separados al principio; se divide en workspace cuando duela, no antes.

## 4. Arquitectura

```text
GitHub PR (opened / synchronize / reopened)
        |
        v
GitHub Action (YAML)  -- descarga el binario y lo ejecuta
        |
        v
+--------------------------- pr-preflight (Rust) ---------------------------+
|                                                                            |
|  cli        argumentos, configuración, códigos de salida                   |
|  git        merge-base, diff --numstat/--name-status, parches acotados     |
|  model      tipos del dominio: ChangedFile, Finding, Report, ContextPack   |
|  rules      motor de reglas deterministas + reglas concretas               |
|  llm        trait LlmClient, cliente HTTP, validación del JSON             |
|  report     render Markdown del comentario y JSON versionado               |
|  github     cliente mínimo: buscar/crear/actualizar comentario, etiquetas  |
|                                                                            |
+----------------------------------------------------------------------------+
        |                                   |
        v                                   v
Comentario resumen en el PR        Informe JSON (artefacto de la Action)
```

### Flujo de ejecución

1. La Action se dispara con el evento del PR y hace checkout con historial suficiente para calcular el merge-base.
2. `pr-preflight analyze --base <sha> --head <sha>` lee el diff con `git` como subproceso. No se usa `git2` en el MVP: invocar `git` es más simple, predecible y suficiente.
3. El motor de reglas produce una lista de `Finding` con severidad, evidencia y recomendación.
4. Si el LLM está activado, se construye un prompt con el resumen del diff, los hallazgos y metadatos del PR, y se pide un `ContextPack` en JSON validado contra esquema. Las citas a archivos que no estén en el diff se descartan.
5. `report` renderiza el comentario Markdown y el JSON. Sin LLM, el comentario sigue siendo útil solo con reglas y estadísticas.
6. `github` busca un comentario previo con el marcador `<!-- pr-preflight -->` y lo actualiza; si no existe, lo crea. También aplica etiquetas opcionales (`preflight:large`, `preflight:needs-docs`, ...).
7. La Action sube el JSON como artefacto para poder analizar resultados sin depender del comentario.

### Estructura del repositorio

```text
pr-preflight/
├── Cargo.toml
├── README.md
├── action.yml                  # GitHub Action compuesta
├── docs/
│   ├── design.md               # este documento, adaptado
│   └── adr/                    # decisiones: 0001-rust.md, 0002-sin-git2.md, ...
├── examples/
│   ├── .pr-preflight.yml
│   └── sample-report.md
├── fixtures/
│   ├── prs/                    # snapshots de PRs para evaluación
│   └── repos/                  # repos mínimos por regla
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── cli.rs
│   ├── config.rs
│   ├── model.rs
│   ├── git.rs
│   ├── rules/
│   │   ├── mod.rs
│   │   ├── size.rs
│   │   ├── docs.rs
│   │   ├── tests.rs
│   │   └── terraform.rs
│   ├── llm/
│   │   ├── mod.rs              # trait LlmClient
│   │   ├── http.rs             # cliente compatible con API tipo OpenAI
│   │   └── mock.rs
│   ├── report.rs
│   └── github.rs
└── tests/
    ├── rules.rs
    ├── report_snapshot.rs
    └── eval.rs
```

Un solo crate con `lib.rs` + `main.rs` permite testear la lógica sin pasar por la CLI. La división en workspace (`core`, `cli`, `github`) se plantea solo si el crate crece o si se quiere reutilizar el núcleo en una futura GitHub App.

### Dependencias previstas

| Crate | Para qué | Nota |
|---|---|---|
| `clap` (derive) | CLI | Subcomandos `analyze`, `eval`, `config check` |
| `serde`, `serde_json` | Modelo, informe JSON, respuestas del LLM | El JSON lleva `schema_version` |
| `serde_yaml_ng` | Configuración `.pr-preflight.yml` | Verificar estado del crate al empezar; alternativa: TOML |
| `anyhow` + `thiserror` | Errores en la CLI y en la librería | `thiserror` en módulos, `anyhow` en `main` |
| `regex`, `globset` | Reglas y patrones de rutas | Compilar patrones una sola vez |
| `reqwest` (blocking, rustls) | GitHub API y LLM | Blocking evita arrastrar `tokio` al MVP |
| `sha2` | Huella del diff para caché y deduplicación | |
| `tracing` | Logs estructurados | Sin volcar diffs ni secretos |
| `insta` (dev) | Snapshot tests del informe | |
| `tempfile` (dev) | Repos temporales en tests | |

Decisiones deliberadas:

- **Sin `tokio`** hasta que haya concurrencia real que lo justifique. El cliente HTTP bloqueante basta para dos llamadas por ejecución.
- **Sin `git2`** en el MVP. Subproceso `git` con salida `-z` para rutas con espacios.
- **Sin SDK de GitHub** al principio. Un cliente mínimo propio (tres operaciones) enseña más y controla mejor los permisos. Si crece, se evalúa `octocrab`.
- **Sin framework de agentes.** La llamada al LLM es una función con entrada y salida tipadas, no un agente con herramientas.

## 5. Modelo de datos

```rust
pub struct ChangedFile {
    pub path: PathBuf,
    pub status: FileStatus,        // Added, Modified, Deleted, Renamed
    pub additions: u32,
    pub deletions: u32,
    pub is_binary: bool,
    pub area: Area,                // Backend, Frontend, Infra, Docs, Tests, Other
}

pub struct Finding {
    pub rule_id: &'static str,     // "PF101"
    pub severity: Severity,        // Info, Warning, Risk
    pub title: String,
    pub evidence: Vec<Evidence>,   // archivos y, si aplica, líneas del diff
    pub recommendation: String,
}

pub struct ContextPack {
    pub intent: String,
    pub change_groups: Vec<ChangeGroup>,   // título, archivos, resumen
    pub reading_order: Vec<PathBuf>,
    pub risks: Vec<Risk>,                  // descripción + archivos citados
    pub open_questions: Vec<String>,
    pub docs_impact: Vec<String>,
    pub confidence: Confidence,            // Low, Medium, High
}

pub struct Report {
    pub schema_version: u32,
    pub pr: PrMetadata,
    pub stats: DiffStats,
    pub findings: Vec<Finding>,
    pub context_pack: Option<ContextPack>,
    pub generated_at: String,
}
```

El `ContextPack` se valida tras recibirlo del LLM: esquema correcto, rutas citadas presentes en el diff, límites de longitud y número máximo de grupos y riesgos. Si la validación falla, se reintenta una vez con el error como feedback y, si vuelve a fallar, el informe se publica sin context pack. Nunca se publica JSON crudo ni texto sin validar.

## 6. Reglas deterministas iniciales

Cada regla tiene identificador estable, severidad por defecto, evidencia y forma de suprimirla. Todas son avisos; ninguna bloquea el merge en el MVP.

| ID | Regla | Severidad | Notas |
|---|---|---|---|
| PF001 | PR grande: supera umbral de líneas o archivos | Warning | Umbrales configurables; excluye generados y lockfiles |
| PF002 | Alcance mezclado: toca áreas sin relación (p. ej. infra + frontend) | Warning | Sugiere división por áreas |
| PF101 | Cambios de código sin documentación asociada | Warning | Solo si el repo declara rutas de docs |
| PF102 | Cambios visibles sin entrada de changelog | Info | Configurable; muchos repos no lo usan |
| PF201 | Módulo Python modificado sin test asociado tocado | Warning | Convenciones `test_*.py`, `*_test.py`, `tests/` |
| PF202 | Componente React modificado sin test asociado | Warning | `*.test.tsx`, `*.spec.tsx`, `__tests__/` |
| PF301 | Terraform: permiso IAM con comodín (`"Action": "*"`, `Resource: "*"`) | Risk | Primera versión por patrones; parser HCL después |
| PF302 | Terraform: exposición pública (`0.0.0.0/0`, bucket público) | Risk | Patrones conocidos, con lista de excepciones |
| PF303 | Terraform: cambio de backend, provider o versión | Warning | Pide nota de migración en la descripción |
| PF401 | Secreto aparente en el diff | Risk | Patrones de alta precisión; nunca se imprime el valor |
| PF402 | Dependencia nueva añadida | Info | Detecta cambios en manifiestos y lockfiles |

Las reglas de Terraform empiezan con patrones de texto acotados a archivos `.tf` y `.tfvars`, con fixtures de falsos positivos. Si el ruido es alto, el siguiente paso es parsear HCL de verdad antes de añadir más reglas.

## 7. Configuración

Archivo opcional `.pr-preflight.yml` en la raíz del repo analizado. Sin archivo, funcionan los valores por defecto.

```yaml
version: 1

size:
  max_changed_lines: 400
  max_changed_files: 20
  ignore:
    - "**/package-lock.json"
    - "**/*.snap"
    - "vendor/**"

areas:
  backend: ["src/**", "app/**"]
  frontend: ["web/**", "frontend/**"]
  infra: ["terraform/**", "infra/**"]
  docs: ["docs/**", "*.md"]

rules:
  PF102: off
  PF201: warning
  PF301: risk

docs:
  paths: ["docs/**", "README.md"]
  require_for: ["backend", "infra"]

llm:
  enabled: false
  max_diff_chars: 60000

labels:
  enabled: true
```

La configuración se valida con `pr-preflight config check` y los errores dicen qué clave falla y qué valores acepta. Una configuración inválida no rompe la Action: se publica un aviso y se sigue con los valores por defecto.

## 8. Integración con GitHub

### GitHub Action

```yaml
name: PR Preflight
on:
  pull_request:
    types: [opened, synchronize, reopened, ready_for_review]

permissions:
  contents: read
  pull-requests: write

jobs:
  preflight:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0
      - uses: <autor>/pr-preflight@v1
        with:
          github-token: ${{ secrets.GITHUB_TOKEN }}
          llm-api-key: ${{ secrets.PREFLIGHT_LLM_API_KEY }}  # opcional
```

La Action es compuesta: descarga el binario publicado en GitHub Releases para la plataforma del runner, verifica su checksum y lo ejecuta. Compilar desde fuente en cada PR sería lento y frágil.

### Seguridad

- Permisos mínimos: `contents: read` y `pull-requests: write`. Nada de `write-all`.
- En PRs desde forks, los secretos no están disponibles: el LLM se desactiva solo y el informe determinista sigue funcionando. No se usa `pull_request_target` con checkout del código del fork.
- La clave del LLM vive en secretos del repo y solo la lee el proceso; nunca se escribe en logs ni en el informe.
- Antes de enviar texto al LLM se redactan patrones de secretos y se acota el tamaño del diff. Si el diff es enorme, se envía el resumen por archivos y los parches de los archivos de mayor riesgo, no todo.
- El contenido del PR se delimita en el prompt como datos no confiables y la salida se valida contra esquema y contra el diff real.
- Límite de coste: una llamada por ejecución, reintento máximo uno, timeout explícito y desactivación con la etiqueta `preflight:skip`.

### Comentario resumen

Estructura fija, escaneable en menos de un minuto:

```markdown
<!-- pr-preflight -->
## PR Preflight

**Intención:** <una o dos frases>
**Tamaño:** 612 líneas en 14 archivos · backend, infra
**Orden de lectura sugerido:** `src/api/orders.py` → `terraform/iam.tf` → ...

### Riesgos
- ...

### Checks
- ⚠️ PF001 PR grande: supera el umbral de 400 líneas
- ⚠️ PF101 Sin cambios de documentación para `backend`
- ✅ Sin secretos aparentes en el diff

### Preguntas para el autor
- ...

<sub>Generado por PR Preflight · `preflight:skip` para desactivar</sub>
```

## 9. Evaluación

Sin evaluación, esto es una demo. Con evaluación, es portfolio serio y argumento para el equipo.

### Dataset

- 20-30 PRs reales ya mergeados, de repos propios o públicos, guardados como fixtures: metadatos, diff, comentarios de review reales y resultado.
- Para cada PR se anota a mano: ¿el context pack anticipó los comentarios importantes?, ¿los hallazgos eran ciertos?, ¿sobraba algo?

### Qué se mide

| Métrica | Cómo | Objetivo inicial |
|---|---|---|
| Precisión de reglas | Hallazgos confirmados / hallazgos totales en el dataset | ≥ 80 % en reglas `Risk` |
| Utilidad del context pack | Puntuación manual 1-5 por PR | Media ≥ 3,5 |
| Citas inventadas | Rutas citadas fuera del diff tras validación | 0 publicadas |
| Tiempo de ejecución | CI, sin LLM / con LLM | < 30 s / < 90 s |
| Ruido | Comentarios por PR | Exactamente 1, actualizado |
| Impacto en review | Tiempo a primera revisión e idas y vueltas, antes/después en piloto | Mejora medible o se replantea |

El comando `pr-preflight eval fixtures/prs/` ejecuta el análisis sobre el dataset con el LLM mockeado o real según flag, y produce una tabla comparable entre versiones. Los snapshot tests con `insta` protegen el formato del informe.

## 10. Backlog

Estimaciones en horas de trabajo concentrado. Cada historia cabe en una o dos sesiones semanales y deja algo demostrable.

### Milestone 0 — Esqueleto que analiza un diff (semana 1)

- [x] **PF-01** Crear el repo, `cargo new`, CI con `fmt`, `clippy` y `test`. *(1 h)*
- [x] **PF-02** CLI con `clap`: subcomando `analyze --base --head --format markdown|json`. *(1 h)*
- [x] **PF-03** Módulo `git`: merge-base y diff `--numstat -z` / `--name-status -z` parseados a `ChangedFile`. *(2 h)*
- [x] **PF-04** Informe Markdown mínimo: estadísticas, archivos agrupados por área y marcador de comentario. *(1 h)*
- [x] **PF-05** Tests con repo temporal: PR pequeño, renombrados, binarios, rutas con espacios. *(1 h)*

*Criterio de salida:* ejecutar la CLI en un repo real y obtener un informe correcto.

### Milestone 1 — Reglas deterministas (semana 2)

- [x] **PF-06** Configuración `.pr-preflight.yml` con valores por defecto y `config check`. *(2 h)*
- [x] **PF-07** Motor de reglas: registro, severidades, supresión por configuración. *(1 h)*
- [x] **PF-08** Reglas PF001 y PF002 (tamaño y alcance mezclado). *(1 h)*
- [x] **PF-09** Reglas PF101 y PF102 (documentación y changelog). *(1 h)*
- [x] **PF-10** Reglas PF201 y PF202 (tests asociados en Python y React). *(2 h)*
- [x] **PF-11** Reglas PF301-PF303 y PF401 (Terraform y secretos) con fixtures de falsos positivos. *(2 h)*

*Criterio de salida:* informe con hallazgos y evidencia sobre PRs reales, sin falsos `Risk` en los fixtures.

### Milestone 2 — GitHub Action y comentario (semana 3)

- [x] **PF-12** Cliente GitHub mínimo en Rust: listar comentarios, crear y actualizar el comentario resumen. *(2 h)*
- [x] **PF-13** Etiquetas `preflight:*` según hallazgos, y respeto a `preflight:skip`. *(1 h)*
- [x] **PF-14** `action.yml` compuesta con descarga del binario y verificación de checksum. *(2 h)*
- [x] **PF-15** Workflow de publicación de binarios en GitHub Releases al etiquetar versión; falta publicar la primera etiqueta. *(2 h)*
- [x] **PF-16** Informe de ejemplo generado desde un diff real en `examples/sample-report.md`; repo demo con capturas, pendiente. *(1 h)*

*Criterio de salida:* abrir un PR en el repo demo y ver un único comentario que se actualiza al hacer push.

### Milestone 3 — Context pack con LLM (semana 4)

- [x] **PF-17** Trait `LlmClient`, mock para tests y cliente HTTP compatible con API tipo OpenAI. *(2 h)*
- [x] **PF-18** Construcción del prompt: diff acotado, redacción de secretos, delimitación de contenido no confiable. *(2 h)*
- [x] **PF-19** Validación del `ContextPack`: esquema, citas dentro del diff, límites, reintento único. *(2 h)*
- [x] **PF-20** Integración en el informe con degradación limpia si el LLM falla o está desactivado. *(1 h)*

*Criterio de salida:* context pack útil en PRs reales y cero citas inventadas publicadas.

### Milestone 4 — Evaluación y pulido (semanas 5-6)

- [ ] **PF-21** Dataset de 20-30 PRs como fixtures con anotaciones manuales. *(3 h)*
- [x] **PF-22** Comando `eval` con tabla de precisión, utilidad y tiempos. *(2 h)*
- [ ] **PF-23** Ajuste de umbrales y reglas según la evaluación; eliminar la regla que más ruido haga. *(2 h)*
- [x] **PF-24** README de portfolio: problema, demo, arquitectura, decisiones, métricas y limitaciones. *(2 h)*
- [ ] **PF-25** Piloto en sombra en PRs propios del trabajo, si la política interna lo permite: solo lectura, sin etiquetas, y registro de métricas. *(continuo)*

*Criterio de salida:* números propios para defender la herramienta ante el equipo, no solo una demo bonita.

### Después del MVP, en orden de valor probable

1. Propuesta de división de PRs grandes por grupos de cambios, no solo por áreas.
2. Borrador de actualización de documentación como sugerencia en el comentario.
3. Sugerencia de reviewers por CODEOWNERS e historial, y avisos de PR estancado. Requiere GitHub App.
4. Parser HCL real para reglas de Terraform más precisas.
5. Análisis de impacto: qué tests deberían ejecutarse según el diff.
6. Panel React de métricas para el equipo, solo si el piloto lo pide.

## 11. Riesgos y decisiones abiertas

| Riesgo o decisión | Mitigación o estado |
|---|---|
| Ruido: el equipo ignora el comentario | Un solo comentario, severidades honestas, supresión fácil, eliminar reglas con baja precisión |
| Falsos positivos en Terraform por patrones de texto | Fixtures de falsos positivos desde el día uno; parser HCL si hace falta |
| Política interna sobre enviar código a un LLM externo | El modo sin LLM es completo y útil; el LLM es opt-in por repo |
| PRs desde forks sin secretos | Degradación automática a modo determinista |
| Curva de aprendizaje de Rust | Alcance semanal pequeño, sin async, sin `git2`, un solo crate |
| Competencia: revisores IA comerciales | No competir en comentarios por línea; diferenciarse en preparación, checks propios y gobierno del flujo |
| ¿Proveedor de LLM por defecto? | Abierto. Interfaz compatible con API tipo OpenAI y configuración por variables de entorno |
| ¿Nombre definitivo? | PR Preflight es provisional; comprobar disponibilidad antes de publicar |

## 12. Plan de adopción

1. **Portfolio:** repo público, demo reproducible, README con métricas de la evaluación y decisiones de diseño enlazadas a ADRs.
2. **Trabajo, en sombra:** usarlo en PRs propios sin imponerlo a nadie; recoger casos donde el informe anticipó un comentario real.
3. **Equipo, piloto:** un repo, dos o tres semanas, métricas antes/después de tiempo a primera revisión e idas y vueltas. Si no mejora, se ajusta o se retira sin drama.
4. **Equipo, adopción:** configuración compartida, reglas propias del equipo y, solo entonces, valorar la GitHub App para enrutado y avisos.

## 13. Definición de terminado del MVP

- [ ] La Action se instala en un repo nuevo en menos de diez minutos siguiendo el README.
- [ ] Un único comentario por PR, actualizado en cada push, con marcador propio.
- [ ] Sin escritura sobre código, sin aprobación y sin merge automáticos.
- [ ] Funciona sin LLM y mejora con LLM, nunca al revés.
- [ ] Evaluación sobre 20-30 PRs con precisión y utilidad registradas.
- [ ] README con problema, demo, arquitectura, métricas y limitaciones conocidas.
