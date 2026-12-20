(() => {
  "use strict";

  // --- Motor Kubelka-Munk (mesmas 10 bandas do servidor Rust) para prévia ao vivo ---
  const BASIS_R = [0.0, 0.0, 0.0, 0.0, 0.02, 0.14, 0.56, 0.92, 0.99, 1.0];
  const BASIS_G = [0.0, 0.02, 0.12, 0.52, 0.78, 0.8, 0.43, 0.08, 0.01, 0.0];
  const BASIS_B = [1.0, 0.98, 0.88, 0.48, 0.2, 0.06, 0.01, 0.0, 0.0, 0.0];
  const MIN_R = 0.004;
  const MAX_R = 0.998;

  function clamp(v, lo, hi) {
    return v < lo ? lo : v > hi ? hi : v;
  }

  function hexToRgb(hex) {
    const s = String(hex || "").trim().replace(/^#/, "");
    if (s.length !== 6) return null;
    const n = parseInt(s, 16);
    if (Number.isNaN(n)) return null;
    return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
  }

  function rgbToHex({ r, g, b }) {
    const h = (v) => clamp(Math.round(v), 0, 255).toString(16).padStart(2, "0").toUpperCase();
    return `#${h(r)}${h(g)}${h(b)}`;
  }

  function srgbToLin(c) {
    return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
  }

  function linToSrgb(c) {
    c = clamp(c, 0, 1);
    return c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055;
  }

  function rgbToOd(rgb) {
    const r = srgbToLin(rgb.r / 255);
    const g = srgbToLin(rgb.g / 255);
    const b = srgbToLin(rgb.b / 255);
    const od = new Array(10);
    for (let i = 0; i < 10; i++) {
      const refl = clamp(r * BASIS_R[i] + g * BASIS_G[i] + b * BASIS_B[i], MIN_R, MAX_R);
      od[i] = -Math.log(refl);
    }
    return od;
  }

  function solve3x3(a, b) {
    a = a.map((row) => row.slice());
    b = b.slice();
    for (let col = 0; col < 3; col++) {
      let pivot = col;
      for (let row = col + 1; row < 3; row++) {
        if (Math.abs(a[row][col]) > Math.abs(a[pivot][col])) pivot = row;
      }
      [a[col], a[pivot]] = [a[pivot], a[col]];
      [b[col], b[pivot]] = [b[pivot], b[col]];
      const diag = a[col][col];
      if (Math.abs(diag) < 1e-12) continue;
      for (let row = col + 1; row < 3; row++) {
        const f = a[row][col] / diag;
        for (let k = col; k < 3; k++) a[row][k] -= f * a[col][k];
        b[row] -= f * b[col];
      }
    }
    const x = [0, 0, 0];
    for (let row = 2; row >= 0; row--) {
      let sum = b[row];
      for (let k = row + 1; k < 3; k++) sum -= a[row][k] * x[k];
      x[row] = Math.abs(a[row][row]) > 1e-12 ? sum / a[row][row] : 0;
    }
    return x;
  }

  function odToRgb(od) {
    const spec = od.map((v) => clamp(Math.exp(-Math.max(0, v)), 0, 1));
    const btb = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
    const bts = [0, 0, 0];
    for (let i = 0; i < 10; i++) {
      const b = [BASIS_R[i], BASIS_G[i], BASIS_B[i]];
      for (let r = 0; r < 3; r++) {
        bts[r] += b[r] * spec[i];
        for (let c = 0; c < 3; c++) btb[r][c] += b[r] * b[c];
      }
    }
    const lin = solve3x3(btb, bts);
    return {
      r: Math.round(linToSrgb(lin[0]) * 255),
      g: Math.round(linToSrgb(lin[1]) * 255),
      b: Math.round(linToSrgb(lin[2]) * 255),
    };
  }

  function rgbToLab(rgb) {
    const r = srgbToLin(rgb.r / 255);
    const g = srgbToLin(rgb.g / 255);
    const b = srgbToLin(rgb.b / 255);
    const x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    const y = 0.2126729 * r + 0.7151522 * g + 0.072175 * b;
    const z = (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883;
    const f = (t) => (t > 216 / 24389 ? Math.cbrt(t) : ((24389 / 27) * t + 16) / 116);
    const fx = f(x);
    const fy = f(y);
    const fz = f(z);
    return { l: 116 * fy - 16, a: 500 * (fx - fy), b: 200 * (fy - fz) };
  }

  function deltaE2000(c1, c2) {
    const deg = (r) => (r * 180) / Math.PI;
    const rad = (d) => (d * Math.PI) / 180;
    const c1ab = Math.hypot(c1.a, c1.b);
    const c2ab = Math.hypot(c2.a, c2.b);
    const cbar = 0.5 * (c1ab + c2ab);
    const cbar7 = Math.pow(cbar, 7);
    const g = 0.5 * (1 - Math.sqrt(cbar7 / (cbar7 + Math.pow(25, 7))));
    const a1p = (1 + g) * c1.a;
    const a2p = (1 + g) * c2.a;
    const c1p = Math.hypot(a1p, c1.b);
    const c2p = Math.hypot(a2p, c2.b);
    const hue = (b, ap) => {
      if (b === 0 && ap === 0) return 0;
      let h = deg(Math.atan2(b, ap));
      return h < 0 ? h + 360 : h;
    };
    const h1p = hue(c1.b, a1p);
    const h2p = hue(c2.b, a2p);
    const dlp = c2.l - c1.l;
    const dcp = c2p - c1p;
    let dhp = 0;
    if (c1p * c2p !== 0) {
      const diff = h2p - h1p;
      dhp = Math.abs(diff) <= 180 ? diff : diff > 180 ? diff - 360 : diff + 360;
    }
    const dHp = 2 * Math.sqrt(c1p * c2p) * Math.sin(rad(dhp / 2));
    const lbp = 0.5 * (c1.l + c2.l);
    const cbp = 0.5 * (c1p + c2p);
    let hbp = h1p + h2p;
    if (c1p * c2p !== 0) {
      if (Math.abs(h1p - h2p) <= 180) hbp = 0.5 * (h1p + h2p);
      else if (h1p + h2p < 360) hbp = 0.5 * (h1p + h2p + 360);
      else hbp = 0.5 * (h1p + h2p - 360);
    }
    const T =
      1 -
      0.17 * Math.cos(rad(hbp - 30)) +
      0.24 * Math.cos(rad(2 * hbp)) +
      0.32 * Math.cos(rad(3 * hbp + 6)) -
      0.2 * Math.cos(rad(4 * hbp - 63));
    const dTheta = 30 * Math.exp(-Math.pow((hbp - 275) / 25, 2));
    const cbp7 = Math.pow(cbp, 7);
    const rc = 2 * Math.sqrt(cbp7 / (cbp7 + Math.pow(25, 7)));
    const lm50 = Math.pow(lbp - 50, 2);
    const sl = 1 + (0.015 * lm50) / Math.sqrt(20 + lm50);
    const sc = 1 + 0.045 * cbp;
    const sh = 1 + 0.015 * cbp * T;
    const rt = -Math.sin(rad(2 * dTheta)) * rc;
    const tl = dlp / sl;
    const tc = dcp / sc;
    const th = dHp / sh;
    return Math.sqrt(Math.max(0, tl * tl + tc * tc + th * th + rt * tc * th));
  }

  function dropsToPercentages(drops) {
    const total = drops.reduce((a, b) => a + b, 0);
    if (total <= 0) return drops.map(() => 0);
    const exact = drops.map((d, i) => {
      const pct = (d * 100) / total;
      const fl = Math.floor(pct);
      return { i, fl, rem: pct - fl, d };
    });
    let rem = 100 - exact.reduce((s, e) => s + e.fl, 0);
    exact.sort((a, b) => b.rem - a.rem || b.d - a.d || a.i - b.i);
    const out = new Array(drops.length).fill(0);
    for (const item of exact) {
      out[item.i] = item.fl + (rem > 0 ? 1 : 0);
      if (rem > 0) rem--;
    }
    return out;
  }

  function simulateMix(entries) {
    const odMix = new Array(10).fill(0);
    let totalW = 0;
    for (const e of entries) {
      if (e.drops <= 0) continue;
      const rgb = hexToRgb(e.hex);
      if (!rgb) continue;
      const od = rgbToOd(rgb);
      const w = e.drops * Math.max(0.1, e.strength || 1.0);
      totalW += w;
      for (let i = 0; i < 10; i++) odMix[i] += w * od[i];
    }
    if (totalW <= 0) return null;
    for (let i = 0; i < 10; i++) odMix[i] /= totalW;
    return odToRgb(odMix);
  }

  // --- 1. Conta-gotas interativo na imagem do projeto (T-07) ---
  function initEyedropper() {
    const root = document.querySelector("[data-eyedropper]");
    if (!root) return;
    const img = root.querySelector("[data-eyedropper-img]");
    const pin = root.querySelector("[data-eyedropper-pin]");
    const swatch = root.querySelector("[data-eyedropper-swatch]");
    const hexLabel = root.querySelector("[data-eyedropper-hex-label]");
    const hexInput = root.querySelector("[data-eyedropper-hex]");
    const colorPicker = root.querySelector("[data-eyedropper-picker]");
    const submitBtn = root.querySelector("[data-eyedropper-submit]");

    if (!img || !hexInput) return;

    const canvas = document.createElement("canvas");
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    let ready = false;

    function syncCanvas() {
      if (!img.naturalWidth || !img.naturalHeight) return;
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      ctx.drawImage(img, 0, 0);
      ready = true;
    }

    if (img.complete && img.naturalWidth > 0) {
      syncCanvas();
    } else {
      img.addEventListener("load", syncCanvas);
    }

    function applyHex(hex) {
      hexInput.value = hex;
      if (colorPicker) colorPicker.value = hex;
      if (swatch) swatch.style.backgroundColor = hex;
      if (hexLabel) hexLabel.textContent = hex;
      if (submitBtn) submitBtn.disabled = false;
    }

    img.addEventListener("click", (ev) => {
      if (!ready) syncCanvas();
      if (!ready) return;
      const rect = img.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;
      const rx = clamp((ev.clientX - rect.left) / rect.width, 0, 1);
      const ry = clamp((ev.clientY - rect.top) / rect.height, 0, 1);
      const px = Math.min(canvas.width - 1, Math.floor(rx * canvas.width));
      const py = Math.min(canvas.height - 1, Math.floor(ry * canvas.height));

      // Média de janela 3x3 para evitar ruído de pixel isolado em fotos/miniaturas
      const x0 = Math.max(0, px - 1);
      const y0 = Math.max(0, py - 1);
      const w = Math.min(canvas.width - x0, 3);
      const h = Math.min(canvas.height - y0, 3);
      const data = ctx.getImageData(x0, y0, w, h).data;
      let r = 0, g = 0, b = 0, count = 0;
      for (let i = 0; i < data.length; i += 4) {
        r += data[i];
        g += data[i + 1];
        b += data[i + 2];
        count++;
      }
      const hex = rgbToHex({ r: r / count, g: g / count, b: b / count });
      applyHex(hex);

      if (pin) {
        pin.style.left = `${(rx * 100).toFixed(2)}%`;
        pin.style.top = `${(ry * 100).toFixed(2)}%`;
        pin.style.backgroundColor = hex;
        pin.classList.remove("hidden");
      }
    });

    if (colorPicker) {
      colorPicker.addEventListener("input", () => {
        applyHex(colorPicker.value.toUpperCase());
      });
    }
  }

  // --- 2. Prato interativo de mistura (T-08) ---
  function initMixingPlates() {
    const benchScript = document.getElementById("bench-paints-data");
    let benchPaints = [];
    if (benchScript) {
      try {
        benchPaints = JSON.parse(benchScript.textContent || "[]");
      } catch (_) {
        benchPaints = [];
      }
    }
    const benchById = new Map(benchPaints.map((p) => [p.id, p]));

    document.querySelectorAll("[data-plate-card]").forEach((card) => {
      const projectId = card.dataset.projectId;
      const colorId = card.dataset.colorId;
      const targetHex = card.dataset.targetHex;
      const targetRgb = hexToRgb(targetHex);
      const targetLab = targetRgb ? rgbToLab(targetRgb) : null;

      let state = [];
      try {
        const parsed = JSON.parse(card.dataset.initialIngredients || "[]");
        state = parsed.map((item) => {
          const bp = benchById.get(item.paint_id);
          return {
            paint_id: item.paint_id,
            code: item.code,
            name: item.name,
            hex: item.hex,
            strength: bp ? bp.strength : 1.0,
            drops: Number(item.drops) || 0,
          };
        });
      } catch (_) {
        state = [];
      }

      const listEl = card.querySelector("[data-plate-ingredients]");
      const dishPool = card.querySelector("[data-plate-pool]");
      const plateBar = card.querySelector("[data-plate-bar]");
      const plateLegend = card.querySelector("[data-plate-legend]");
      const mixedSwatch = card.querySelector("[data-mixed-swatch]");
      const mixedHexEl = card.querySelector("[data-mixed-hex]");
      const scoreBadge = card.querySelector("[data-match-badge]");
      const totalDropsEl = card.querySelector("[data-total-drops]");
      const saveBtn = card.querySelector("[data-plate-save]");
      const statusEl = card.querySelector("[data-plate-status]");
      const addSelect = card.querySelector("[data-plate-add-select]");
      const addBtn = card.querySelector("[data-plate-add-btn]");
      const batchBtns = card.querySelectorAll("[data-batch-drops]");

      function setSaveButtonState(isDirty, hasActive) {
        if (!saveBtn) return;
        saveBtn.disabled = !isDirty || !hasActive;
        saveBtn.className = isDirty && hasActive
          ? "inline-flex min-h-[40px] items-center gap-1.5 rounded-lg bg-accent px-3.5 py-1.5 text-xs font-medium text-white transition hover:bg-accent-hover"
          : "inline-flex min-h-[40px] items-center gap-1.5 rounded-lg border border-rule bg-white px-3.5 py-1.5 text-xs font-medium text-muted transition disabled:cursor-default disabled:opacity-60";
      }

      function setStatus(msg, isError) {
        if (!statusEl) return;
        statusEl.textContent = msg || "";
        statusEl.className = isError
          ? "text-xs text-danger"
          : "text-xs text-success";
      }

      function renderPlate(markDirty) {
        const active = state.filter((i) => i.drops > 0);
        const total = active.reduce((s, i) => s + i.drops, 0);
        const pcts = dropsToPercentages(active.map((i) => i.drops));

        if (totalDropsEl) {
          totalDropsEl.textContent = `Lote de ${total} ${total === 1 ? "gota" : "gotas"}`;
        }

        const mixedRgb = simulateMix(active);
        if (mixedRgb && targetLab) {
          const hex = rgbToHex(mixedRgb);
          const de = deltaE2000(targetLab, rgbToLab(mixedRgb));
          const score = Math.round(1000 * Math.exp(-Math.max(0, de) / 30)) / 10;

          if (mixedSwatch) mixedSwatch.style.backgroundColor = hex;
          if (mixedHexEl) mixedHexEl.textContent = hex;
          if (dishPool) dishPool.style.backgroundColor = hex;
          if (scoreBadge) {
            scoreBadge.textContent = `${Math.round(score)}% fidelidade`;
            scoreBadge.className =
              score >= 85
                ? "inline-block rounded-full bg-success/10 px-2.5 py-1 font-mono text-xs font-medium text-success"
                : score >= 70
                  ? "inline-block rounded-full bg-warning/10 px-2.5 py-1 font-mono text-xs font-medium text-warning"
                  : "inline-block rounded-full bg-danger/10 px-2.5 py-1 font-mono text-xs font-medium text-danger";
          }
        }

        // Atualiza barra proporcional visual e legenda compacta ao lado do prato
        if (plateBar) {
          plateBar.innerHTML = "";
          active.forEach((item, idx) => {
            const seg = document.createElement("span");
            seg.style.width = `${pcts[idx]}%`;
            seg.style.backgroundColor = item.hex;
            seg.title = `#${item.code} ${item.name} — ${pcts[idx]}%`;
            plateBar.appendChild(seg);
          });
        }

        if (plateLegend) {
          plateLegend.innerHTML = "";
          active.forEach((item, idx) => {
            const chip = document.createElement("span");
            chip.className = "inline-flex items-center gap-1.5 font-mono";
            const dot = document.createElement("span");
            dot.className = "h-2.5 w-2.5 rounded-full border border-ink/20";
            dot.style.backgroundColor = item.hex;
            const txt = document.createElement("span");
            txt.textContent = `#${item.code} · ${pcts[idx]}%`;
            chip.append(dot, txt);
            plateLegend.appendChild(chip);
          });
        }

        // Renderiza controles +1 / -1 por ingrediente com área de toque confortável
        if (listEl) {
          listEl.innerHTML = "";
          if (active.length === 0) {
            const empty = document.createElement("p");
            empty.className = "text-xs text-muted";
            empty.textContent = "Adicione pelo menos 1 gota de alguma tinta da sua bancada.";
            listEl.appendChild(empty);
          } else {
            active.forEach((item, idx) => {
              const li = document.createElement("li");
              li.className = "flex flex-wrap items-center justify-between gap-2 text-sm";

              const left = document.createElement("div");
              left.className = "flex min-w-0 items-center gap-2";
              const sw = document.createElement("span");
              sw.className = "h-4 w-4 shrink-0 rounded border border-ink/15";
              sw.style.backgroundColor = item.hex;
              const code = document.createElement("span");
              code.className = "font-mono text-xs text-muted";
              code.textContent = `#${item.code}`;
              const name = document.createElement("span");
              name.className = "truncate font-medium text-ink";
              name.textContent = item.name;
              left.append(sw, code, name);

              const right = document.createElement("div");
              right.className = "flex shrink-0 items-center gap-1.5";

              const minus = document.createElement("button");
              minus.type = "button";
              minus.className =
                "flex h-11 w-11 sm:h-9 sm:w-9 items-center justify-center rounded-lg border border-rule bg-white font-mono text-base font-medium text-ink transition hover:bg-paper-2";
              minus.setAttribute("aria-label", `Remover 1 gota de ${item.name}`);
              minus.textContent = "−";
              minus.addEventListener("click", () => {
                if (active.length === 1 && item.drops <= 1) return;
                item.drops = Math.max(0, item.drops - 1);
                state = state.filter((s) => s.drops > 0);
                renderPlate(true);
              });

              const count = document.createElement("span");
              count.className = "min-w-[98px] text-center font-mono text-xs font-medium text-ink";
              count.textContent = `${item.drops} ${item.drops === 1 ? "gota" : "gotas"} (${pcts[idx]}%)`;

              const plus = document.createElement("button");
              plus.type = "button";
              plus.className =
                "flex h-11 w-11 sm:h-9 sm:w-9 items-center justify-center rounded-lg border border-rule bg-white font-mono text-base font-medium text-ink transition hover:bg-paper-2";
              plus.setAttribute("aria-label", `Adicionar 1 gota de ${item.name}`);
              plus.textContent = "+";
              plus.addEventListener("click", () => {
                item.drops = Math.min(200, item.drops + 1);
                renderPlate(true);
              });

              right.append(minus, count, plus);
              li.append(left, right);
              listEl.appendChild(li);
            });
          }
        }

        if (markDirty) {
          setSaveButtonState(true, active.length > 0);
          setStatus("Ajuste não salvo", false);
        } else {
          setSaveButtonState(false, active.length > 0);
        }
      }

      if (addBtn && addSelect) {
        addBtn.addEventListener("click", () => {
          const pid = addSelect.value;
          if (!pid) return;
          const bp = benchById.get(pid);
          if (!bp) return;
          const existing = state.find((s) => s.paint_id === pid);
          if (existing) {
            existing.drops += 1;
          } else {
            state.push({
              paint_id: bp.id,
              code: bp.code,
              name: bp.name,
              hex: bp.hex,
              strength: bp.strength,
              drops: 1,
            });
          }
          renderPlate(true);
        });
      }

      batchBtns.forEach((btn) => {
        btn.addEventListener("click", async () => {
          const drops = Number(btn.dataset.batchDrops);
          if (!drops) return;
          setStatus("Recalculando lote...", false);
          try {
            const resp = await fetch(`/projetos/${projectId}/cores/${colorId}/lote`, {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ total_drops: drops }),
            });
            if (!resp.ok) throw new Error("Falha ao recalcular lote");
            const recipe = await resp.json();
            state = (recipe.ingredients || []).map((item) => {
              const bp = benchById.get(item.paint_id);
              return {
                paint_id: item.paint_id,
                code: item.code,
                name: item.name,
                hex: item.hex,
                strength: bp ? bp.strength : 1.0,
                drops: Number(item.drops) || 0,
              };
            });
            batchBtns.forEach((b) => {
              const activeBtn = Number(b.dataset.batchDrops) === drops;
              b.className = activeBtn
                ? "min-h-[34px] rounded-md border border-ink bg-ink px-2.5 py-1 font-mono text-[11px] font-medium text-white"
                : "min-h-[34px] rounded-md border border-rule bg-white px-2.5 py-1 font-mono text-[11px] text-muted transition hover:bg-paper-2 hover:text-ink";
            });
            renderPlate(false);
            setStatus(`Lote de ${drops} gotas salvo!`, false);
          } catch (_) {
            setStatus("Erro ao trocar lote. Tente novamente.", true);
          }
        });
      });

      if (saveBtn) {
        saveBtn.addEventListener("click", async () => {
          const items = state
            .filter((i) => i.drops > 0)
            .map((i) => ({ paint_id: i.paint_id, drops: i.drops }));
          if (items.length === 0) return;
          saveBtn.disabled = true;
          setStatus("Salvando...", false);
          try {
            const resp = await fetch(`/projetos/${projectId}/cores/${colorId}/receita`, {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ items }),
            });
            if (!resp.ok) throw new Error("Erro ao salvar");
            const recipe = await resp.json();
            state = (recipe.ingredients || []).map((item) => {
              const bp = benchById.get(item.paint_id);
              return {
                paint_id: item.paint_id,
                code: item.code,
                name: item.name,
                hex: item.hex,
                strength: bp ? bp.strength : 1.0,
                drops: Number(item.drops) || 0,
              };
            });
            renderPlate(false);
            setStatus("Receita salva no caderno!", false);
          } catch (_) {
            setStatus("Erro ao salvar. Seus ajustes continuam aqui; tente novamente.", true);
          } finally {
            saveBtn.disabled = false;
          }
        });
      }

      if (state.length > 0) {
        renderPlate(false);
      }
    });
  }

  // --- 3. Usabilidade: preservar scroll na bancada, confirmação destrutiva e renomear discreto ---
  function initUsabilityHelpers() {
    // Preserva posição de scroll ao marcar/desmarcar potes na Bancada
    const scrollKey = "mistura_scroll_y";
    const savedY = sessionStorage.getItem(scrollKey);
    if (savedY !== null) {
      sessionStorage.removeItem(scrollKey);
      const y = parseInt(savedY, 10);
      if (!Number.isNaN(y) && y > 0) {
        window.scrollTo({ top: y, behavior: "instant" });
      }
    }
    document.querySelectorAll("form[data-preserve-scroll]").forEach((form) => {
      form.addEventListener("submit", () => {
        sessionStorage.setItem(scrollKey, String(window.scrollY || 0));
      });
    });

    // Confirmação em ações destrutivas (excluir projeto ou remover cor)
    document.querySelectorAll("form[data-confirm]").forEach((form) => {
      form.addEventListener("submit", (ev) => {
        const msg = form.getAttribute("data-confirm");
        if (msg && !window.confirm(msg)) {
          ev.preventDefault();
        }
      });
    });

    // Mostra botão "Salvar" no nome da cor apenas quando o usuário edita
    document.querySelectorAll("form[data-rename-form]").forEach((form) => {
      const input = form.querySelector("input[name='label']");
      const btn = form.querySelector("[data-rename-submit]");
      if (!input || !btn) return;
      const initial = input.getAttribute("data-initial-label") || input.value;
      const sync = () => {
        const changed = input.value.trim() !== "" && input.value.trim() !== initial.trim();
        btn.classList.toggle("hidden", !changed);
      };
      input.addEventListener("input", sync);
    });

    // Inclinação suave 3D no quadro da miniatura (inspirado no Poison Studio)
    if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      document.querySelectorAll("[data-hero-tilt]").forEach((stage) => {
        const card = stage.querySelector("[data-hero-tilt-card]");
        if (!card) return;
        stage.addEventListener("mousemove", (ev) => {
          const rect = stage.getBoundingClientRect();
          const x = (ev.clientX - rect.left) / rect.width - 0.5;
          const y = (ev.clientY - rect.top) / rect.height - 0.5;
          card.style.transform = `perspective(900px) rotateY(${(x * 7).toFixed(2)}deg) rotateX(${(-y * 6).toFixed(2)}deg) scale(1.01)`;
        });
        stage.addEventListener("mouseleave", () => {
          card.style.transform = "";
        });
      });
    }

    // Revelação interativa da miniatura: primer cinza -> versão pintada
    document.querySelectorAll("[data-hero-paint-stage]").forEach((stage) => {
      const paintedLayer = stage.querySelector(".hero-painted-layer");
      const wrap = stage.parentElement;
      const label = wrap ? wrap.querySelector("[data-hero-paint-label]") : null;
      const bar = wrap ? wrap.querySelector("[data-hero-paint-bar]") : null;
      if (!paintedLayer) return;

      const TARGET_DISTANCE = 420; // px de movimento sobre a miniatura para completar a pintura
      let painted = false;
      let progress = 0;
      let lastPt = null;

      const setOrigin = (clientX, clientY) => {
        const rect = paintedLayer.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) return;
        const px = clamp(((clientX - rect.left) / rect.width) * 100, 0, 100);
        const py = clamp(((clientY - rect.top) / rect.height) * 100, 0, 100);
        stage.style.setProperty("--paint-x", `${px.toFixed(1)}%`);
        stage.style.setProperty("--paint-y", `${py.toFixed(1)}%`);
      };

      const syncUi = () => {
        stage.dataset.painted = painted ? "true" : "false";
        if (bar) {
          bar.style.width = `${Math.round((painted ? 1 : progress) * 100)}%`;
        }
        if (label) {
          if (painted) {
            label.textContent = "Pintura concluída · clique para voltar ao primer";
          } else if (progress > 0.05) {
            label.textContent = `Pintando miniatura · ${Math.round(progress * 100)}%`;
          } else {
            label.textContent = "Passe o cursor ou clique para pintar";
          }
        }
      };

      const completePaint = () => {
        const rect = paintedLayer.getBoundingClientRect();
        const fullRadius = Math.ceil(Math.hypot(rect.width || 800, rect.height || 800)) + 40;
        painted = true;
        progress = 1;
        stage.classList.remove("is-brushing");
        stage.style.setProperty("--reveal-r", `${fullRadius}px`);
        syncUi();
      };

      const resetPrimer = () => {
        painted = false;
        progress = 0;
        lastPt = null;
        stage.classList.remove("is-brushing");
        stage.style.setProperty("--reveal-r", "0px");
        syncUi();
      };

      stage.addEventListener("pointermove", (ev) => {
        if (painted) return;
        setOrigin(ev.clientX, ev.clientY);
        stage.classList.add("is-brushing");
        if (lastPt) {
          const dist = Math.hypot(ev.clientX - lastPt.x, ev.clientY - lastPt.y);
          progress = clamp(progress + dist / TARGET_DISTANCE, 0, 1);
        } else {
          progress = Math.max(progress, 0.08);
        }
        lastPt = { x: ev.clientX, y: ev.clientY };

        if (progress >= 1) {
          completePaint();
          return;
        }
        const rect = paintedLayer.getBoundingClientRect();
        const maxSide = Math.max(rect.width, rect.height) || 500;
        const radiusPx = maxSide * (0.14 + progress * 0.34);
        stage.style.setProperty("--reveal-r", `${radiusPx.toFixed(1)}px`);
        syncUi();
      });

      stage.addEventListener("pointerleave", () => {
        lastPt = null;
        if (painted) return;
        stage.classList.remove("is-brushing");
        progress = 0;
        stage.style.setProperty("--reveal-r", "0px");
        syncUi();
      });

      stage.addEventListener("click", (ev) => {
        setOrigin(ev.clientX, ev.clientY);
        if (painted) {
          resetPrimer();
        } else {
          completePaint();
        }
      });

      stage.addEventListener("keydown", (ev) => {
        if (ev.key === "Enter" || ev.key === " ") {
          ev.preventDefault();
          stage.style.setProperty("--paint-x", "50%");
          stage.style.setProperty("--paint-y", "50%");
          if (painted) {
            resetPrimer();
          } else {
            completePaint();
          }
        }
      });
    });
  }

  document.addEventListener("DOMContentLoaded", () => {
    initEyedropper();
    initMixingPlates();
    initUsabilityHelpers();
  });
})();
