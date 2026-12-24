<!-- pr-preflight -->
## PR Preflight

**Intención:** Change pricing and bucket access

**Tamaño:** 6 líneas cambiadas en 2 archivos · backend, infra

**Orden de lectura sugerido:** `terraform/main.tf` → `src/pricing.py`

### Checks

- 🛑 **PF302** Terraform public exposure
  - `terraform/main.tf`: public storage access
  - Recomendación: Confirm this exposure is intentional and documented.
- ⚠️ **PF002** Mixed scope: touches backend, infra
  - `src/pricing.py`: backend change
  - `terraform/main.tf`: infra change
  - Recomendación: If these changes are independent, split them into separate PRs per area.
- ⚠️ **PF101** Code changed without associated documentation
  - `src/pricing.py`: backend change with no docs change in this PR
  - `terraform/main.tf`: infra change with no docs change in this PR
  - Recomendación: Update the relevant documentation, or state in the PR why none is needed.
- ⚠️ **PF201** Python module changed without an associated test change
  - `src/pricing.py`: no matching test file in this PR
  - Recomendación: Add or update the associated test, or explain why existing coverage is enough.
- ℹ️ **PF102** No changelog entry in this PR
  - `src/pricing.py`: user-visible area changed
  - `terraform/main.tf`: user-visible area changed
  - Recomendación: Add a changelog entry if this project keeps one; disable PF102 otherwise.

<details>
<summary>Archivos por área</summary>

- **backend:** `src/pricing.py` (+1 −1)
- **infra:** `terraform/main.tf` (+3 −1)

</details>

<sub>Generado por PR Preflight · LLM: disabled · etiqueta `preflight:skip` para desactivar</sub>

