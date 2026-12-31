(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const appWindow = window.__TAURI__.window.getCurrentWindow();

  const PAGES = [
    { id: "optimize", title: "优化" },
    { id: "apps", title: "安装" },
    { id: "tools", title: "工具" },
    { id: "logs", title: "日志" },
  ];

  const state = {
    page: "optimize",
    settingsOpen: false,
    running: false,
    steps: [],
    stepChecked: [],
    nvidiaChecked: true,
    apps: [],
    appChecked: [],
    appSilent: false,
    hasEmbeddedNpi: true,
    logLines: 0,
    logWarns: 0,
    logErrs: 0,
  };

  const $ = (id) => document.getElementById(id);

  function setStatus(text, mode = "idle") {
    $("status-text").textContent = text;
    const dot = $("status-dot");
    dot.classList.remove("running", "warn");
    if (mode === "running") dot.classList.add("running");
    if (mode === "warn") dot.classList.add("warn");
  }

  function updateLogBadge() {
    const badge = $("logs-badge");
    if (state.logErrs > 0 || state.logWarns > 0) {
      badge.hidden = false;
      badge.classList.toggle("err", state.logErrs > 0);
    } else {
      badge.hidden = true;
    }
    $("logs-stats").textContent = `${state.logLines} 行 · ${state.logWarns} 警 · ${state.logErrs} 错`;
  }

  function appendLog(ts, text, level = "info") {
    state.logLines += 1;
    if (level === "warn" || level === "skip") state.logWarns += 1;
    if (level === "err") state.logErrs += 1;
    updateLogBadge();

    const view = $("log-view");
    const row = document.createElement("div");
    row.className = "log-line";
    const tsSpan = document.createElement("span");
    tsSpan.className = "log-ts";
    tsSpan.textContent = `[${ts}]`;
    const msgSpan = document.createElement("span");
    if (level !== "info" && level !== "cmd") msgSpan.className = `log-${level}`;
    msgSpan.textContent = text;
    row.append(tsSpan, msgSpan);
    view.appendChild(row);
    view.scrollTop = view.scrollHeight;

    $("hero-log").textContent = `[${ts}] ${text}`;
  }

  function switchPage(pageId) {
    const idx = PAGES.findIndex((p) => p.id === pageId);
    if (idx < 0) return;
    state.page = pageId;
    if (pageId !== "optimize" && state.settingsOpen) {
      setDrawerOpen(false);
    }

    document.querySelectorAll(".nav-item").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.page === pageId);
    });
    $("nav-indicator").style.transform = `translateY(${idx * 40}px)`;
    $("page-title").textContent = PAGES[idx].title;

    PAGES.forEach((p) => {
      $(`page-${p.id}`).classList.toggle("active", p.id === pageId);
    });

    const gear = $("btn-settings");
    gear.classList.toggle("hidden", pageId !== "optimize");
  }

  function setDrawerOpen(open) {
    if (state.page !== "optimize" && open) return;
    state.settingsOpen = open;
    $("settings-drawer").classList.toggle("open", open);
    $("drawer-veil").classList.toggle("open", open);
    $("settings-drawer").setAttribute("aria-hidden", open ? "false" : "true");
    $("btn-settings").classList.toggle("open", open);
  }

  function updateOptMeta() {
    const sel = state.stepChecked.filter(Boolean).length;
    const total = state.steps.length;
    $("opt-count-meta").textContent = `${sel} / ${total} 已开启`;
    if (!state.running) {
      $("hero-caption").textContent = `已开启 ${sel} / ${total} 项`;
    }
  }

  function renderOptList() {
    const box = $("opt-list");
    box.innerHTML = "";
    state.steps.forEach((s, i) => {
      const row = document.createElement("div");
      row.className = "opt-row";

      const info = document.createElement("div");
      info.className = "row-info";
      const t = document.createElement("div");
      t.className = "row-title" + (state.stepChecked[i] ? "" : " muted");
      t.textContent = s.label;
      info.append(t);

      const runBtn = document.createElement("button");
      runBtn.type = "button";
      runBtn.className = "glass-btn xs-btn";
      runBtn.textContent = "执行";
      runBtn.addEventListener("click", () => {
        invoke("run_opt_steps", { steps: [i], nvidiaApp: state.nvidiaChecked });
      });

      const label = document.createElement("label");
      label.className = "switch-wrap";
      const chk = document.createElement("input");
      chk.type = "checkbox";
      chk.checked = state.stepChecked[i];
      chk.addEventListener("change", () => {
        state.stepChecked[i] = chk.checked;
        t.classList.toggle("muted", !chk.checked);
        updateOptMeta();
      });
      const sw = document.createElement("span");
      sw.className = "switch";
      label.append(chk, sw);

      row.append(info, runBtn, label);
      box.appendChild(row);

      if (i === 11) {
        const subRow = document.createElement("div");
        subRow.className = "opt-sub-row";
        const span = document.createElement("span");
        span.textContent = "↳ 含 NVIDIA App";
        const subLbl = document.createElement("label");
        subLbl.className = "switch-wrap";
        const nChk = document.createElement("input");
        nChk.type = "checkbox";
        nChk.checked = state.nvidiaChecked;
        nChk.addEventListener("change", () => {
          state.nvidiaChecked = nChk.checked;
        });
        const nSw = document.createElement("span");
        nSw.className = "switch";
        subLbl.append(nChk, nSw);
        subRow.append(span, subLbl);
        box.appendChild(subRow);
      }
    });
    updateOptMeta();
  }

  function updateAppsMeta() {
    const sel = state.appChecked.filter(Boolean).length;
    const inst = state.apps.filter((a) => a.installed).length;
    $("apps-installed-meta").textContent = `${inst} 已安装`;
    if (!state.running) {
      $("btn-apps-batch").textContent = `安装 (${sel})`;
    }
  }

  function renderAppsList() {
    const box = $("apps-list");
    box.innerHTML = "";
    state.apps.forEach((a, i) => {
      const row = document.createElement("div");
      row.className = "app-row";

      const img = document.createElement("img");
      img.className = "app-icon";
      img.src = a.icon;
      img.alt = a.name;

      const info = document.createElement("div");
      info.className = "row-info";
      const t = document.createElement("div");
      t.className = "row-title";
      t.textContent = a.name;
      info.append(t);
      if (a.installed) {
        const sub = document.createElement("div");
        sub.className = "row-sub ok";
        sub.textContent = "已安装";
        info.append(sub);
      }

      const webBtn = document.createElement("button");
      webBtn.type = "button";
      webBtn.className = "glass-btn xs-btn";
      webBtn.textContent = "官网";
      webBtn.addEventListener("click", () => invoke("open_app_site", { idx: i }));

      const getBtn = document.createElement("button");
      getBtn.type = "button";
      getBtn.className = "glass-btn xs-btn strong";
      getBtn.textContent = "安装";
      getBtn.addEventListener("click", () => {
        invoke("run_apps_install", { indices: [i], silent: state.appSilent });
      });

      const label = document.createElement("label");
      label.className = "switch-wrap";
      const chk = document.createElement("input");
      chk.type = "checkbox";
      chk.checked = state.appChecked[i];
      chk.addEventListener("change", () => {
        state.appChecked[i] = chk.checked;
        updateAppsMeta();
      });
      const sw = document.createElement("span");
      sw.className = "switch";
      label.append(chk, sw);

      row.append(img, info, webBtn, getBtn, label);
      box.appendChild(row);
    });
    updateAppsMeta();
  }

  function renderNpiRules(rules) {
    const box = $("npi-rules");
    box.innerHTML = "";
    if (!rules || rules.length === 0) return;
    rules.forEach((r) => {
      const item = document.createElement("div");
      item.className = "rule-item";
      const left = document.createElement("span");
      left.textContent = r.exe;
      const right = document.createElement("span");
      right.textContent = r.mode;
      item.append(left, right);
      item.addEventListener("click", () => {
        $("input-npi-exe").value = r.exe;
      });
      box.appendChild(item);
    });
  }

  function wireEvents() {
    // Nav
    document.querySelectorAll(".nav-item").forEach((btn) => {
      btn.addEventListener("click", () => switchPage(btn.dataset.page));
    });

    // Window buttons
    $("btn-min").addEventListener("click", () => appWindow.minimize());
    $("btn-close").addEventListener("click", () => appWindow.close());
    $("btn-settings").addEventListener("click", () => setDrawerOpen(!state.settingsOpen));
    $("btn-drawer-close").addEventListener("click", () => setDrawerOpen(false));
    $("drawer-veil").addEventListener("click", () => setDrawerOpen(false));

    // Optimize Hero CTA
    $("btn-start").addEventListener("click", () => {
      if (state.running) return;
      const steps = state.stepChecked.map((on, i) => (on ? i : -1)).filter((i) => i >= 0);
      invoke("run_opt_steps", { steps, nvidiaApp: state.nvidiaChecked });
    });

    // Optimize drawer quick chips
    $("btn-opt-all").addEventListener("click", () => {
      state.stepChecked = state.steps.map(() => true);
      renderOptList();
    });
    $("btn-opt-none").addEventListener("click", () => {
      state.stepChecked = state.steps.map(() => false);
      renderOptList();
    });
    $("btn-opt-sys").addEventListener("click", () => {
      state.stepChecked = state.steps.map((_, i) => i < 8);
      renderOptList();
    });

    // Apps controls
    $("btn-apps-all").addEventListener("click", () => {
      state.appChecked = state.apps.map(() => true);
      renderAppsList();
    });
    $("btn-apps-none").addEventListener("click", () => {
      state.appChecked = state.apps.map(() => false);
      renderAppsList();
    });
    $("chk-apps-silent").addEventListener("change", (e) => {
      state.appSilent = e.target.checked;
    });
    $("btn-apps-batch").addEventListener("click", () => {
      if (state.running) return;
      const indices = state.appChecked.map((on, i) => (on ? i : -1)).filter((i) => i >= 0);
      invoke("run_apps_install", { indices, silent: state.appSilent });
    });

    // Tools controls
    $("btn-repo").addEventListener("click", () => invoke("open_repo_url"));
    $("btn-bsod-scan").addEventListener("click", () => invoke("bsod_scan"));
    $("btn-bsod-open").addEventListener("click", () => invoke("open_minidump"));
    $("btn-rec-browse").addEventListener("click", async () => {
      const dir = await invoke("pick_folder_dialog", { title: "选择 NVIDIA App 视频录制目标文件夹" });
      if (dir) $("input-rec-path").value = dir;
    });
    $("btn-rec-refresh").addEventListener("click", () => invoke("rec_refresh"));
    $("btn-rec-apply").addEventListener("click", () => {
      invoke("rec_migrate", {
        target: $("input-rec-path").value,
        moveFiles: $("chk-rec-move").checked,
        syncTemp: $("chk-rec-temp").checked,
      });
    });

    $("btn-npi-dl").addEventListener("click", () => invoke("npi_prepare"));
    $("btn-npi-open").addEventListener("click", () => invoke("npi_open_gui"));
    $("btn-npi-browse").addEventListener("click", async () => {
      const exe = await invoke("pick_exe_dialog", { title: "选择要开关 NVIDIA 覆盖层的程序 (.exe)" });
      if (exe) $("input-npi-exe").value = exe;
    });
    $("btn-npi-scan").addEventListener("click", () => invoke("npi_scan"));
    $("btn-npi-disable").addEventListener("click", () => {
      invoke("npi_apply", { exe: $("input-npi-exe").value, mode: "disable" });
    });
    $("btn-npi-allow").addEventListener("click", () => {
      invoke("npi_apply", { exe: $("input-npi-exe").value, mode: "allow" });
    });
    $("btn-npi-default").addEventListener("click", () => {
      invoke("npi_apply", { exe: $("input-npi-exe").value, mode: "default" });
    });

    // Logs controls
    $("btn-log-copy").addEventListener("click", async () => {
      const txt = await invoke("get_log_export_text");
      try {
        await navigator.clipboard.writeText(txt);
        const ts = new Date().toTimeString().slice(0, 8);
        appendLog(ts, `✔ 已复制完整诊断日志到剪贴板（${txt.length} 字符）。`, "ok");
      } catch {
        const ts = new Date().toTimeString().slice(0, 8);
        appendLog(ts, "✘ 复制失败：剪贴板不可用。", "err");
      }
    });
    $("btn-log-export").addEventListener("click", () => invoke("export_log_dialog"));
    $("btn-log-dir").addEventListener("click", () => invoke("open_log_dir"));
    $("btn-log-clear").addEventListener("click", () => {
      $("log-view").innerHTML = "";
      state.logLines = 0;
      state.logWarns = 0;
      state.logErrs = 0;
      updateLogBadge();
      invoke("clear_log_view");
    });

    // 快捷键（便于操作及自动化截图切换页面）
    window.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && state.settingsOpen) {
        setDrawerOpen(false);
        return;
      }
      if (e.altKey) {
        if (e.key === "1") { e.preventDefault(); switchPage("optimize"); }
        if (e.key === "2") { e.preventDefault(); switchPage("apps"); }
        if (e.key === "3") { e.preventDefault(); switchPage("tools"); }
        if (e.key === "4") { e.preventDefault(); switchPage("logs"); }
        if (e.key.toLowerCase() === "s") {
          e.preventDefault();
          if (state.page === "optimize") setDrawerOpen(!state.settingsOpen);
        }
      }
    });
  }

  async function init() {
    wireEvents();

    const data = await invoke("get_init_state");
    $("app-version").textContent = `v${data.version}`;
    state.steps = data.steps;
    state.stepChecked = data.steps.map(() => true); // 默认全开
    state.apps = data.apps;
    state.appChecked = data.apps.map(() => true);  // 默认全开
    state.hasEmbeddedNpi = data.has_embedded_npi;
    $("btn-npi-dl").textContent = data.has_embedded_npi ? "释放工具" : "下载工具";
    $("bsod-status").textContent = data.bsod_status;
    $("rec-current").textContent = data.rec_current_path;
    renderOptList();
    renderAppsList();
    renderNpiRules(data.npi_rules);

    const now = new Date().toTimeString().slice(0, 8);
    appendLog(now, `日志路径: ${data.log_path}`, "info");

    await listen("ui-log", ({ payload }) => {
      appendLog(payload.ts, payload.text, payload.level);
    });
    await listen("job-progress", ({ payload }) => {
      state.running = true;
      state.baseLabel = payload.label;
      const pct = payload.total > 0 ? Math.max(6, Math.round((payload.done / payload.total) * 100)) : 20;
      $("hero-progress").hidden = false;
      $("hero-progress-bar").style.width = `${pct}%`;
      $("global-progress").hidden = false;
      $("global-progress-bar").style.width = `${pct}%`;
      $("hero-label").textContent = `${Math.min(payload.done + 1, Math.max(1, payload.total))}/${Math.max(1, payload.total)}`;
      $("btn-start").classList.add("running");
      $("hero-caption").textContent = payload.label;
      $("btn-apps-batch").textContent = `${Math.min(payload.done + 1, Math.max(1, payload.total))}/${Math.max(1, payload.total)}`;
      setStatus(payload.label, "running");
    });
    await listen("sub-progress", ({ payload }) => {
      if (!state.running) return;
      const pct = Math.max(4, Math.min(100, Number(payload) || 0));
      $("global-progress").hidden = false;
      $("global-progress-bar").style.width = `${pct}%`;
      $("hero-progress").hidden = false;
      $("hero-progress-bar").style.width = `${pct}%`;
      const base = state.baseLabel || "正在启用";
      setStatus(`${base} · ${pct}%`, "running");
      $("hero-caption").textContent = `${base} · ${pct}%`;
    });
    await listen("opt-done", ({ payload }) => {
      $("hero-caption").textContent = `完成 ${payload.ok} · 跳过 ${payload.skip} · 提示 ${payload.issue}`;
      setStatus(
        payload.issue > 0 ? `完成 ${payload.ok} · 提示 ${payload.issue}` : `完成 ${payload.ok} · 跳过 ${payload.skip}`,
        payload.issue > 0 ? "warn" : "idle"
      );
    });
    await listen("job-done", () => {
      state.running = false;
      $("hero-progress").hidden = true;
      $("global-progress").hidden = true;
      $("hero-label").textContent = "开始";
      $("btn-start").classList.remove("running");
      updateOptMeta();
      updateAppsMeta();
      if ($("status-dot").classList.contains("running")) {
        setStatus("就绪 · 管理员", "idle");
      }
    });
    await listen("bsod-status", ({ payload }) => {
      $("bsod-status").textContent = payload;
    });
    await listen("rec-path", ({ payload }) => {
      $("rec-current").textContent = payload;
      if (/^[A-Za-z]:\\/.test(payload)) {
        $("input-rec-path").value = payload;
      }
    });
    await listen("npi-scanned", ({ payload }) => {
      const box = $("npi-scanned");
      box.innerHTML = "";
      if (!payload || payload.length === 0) {
        box.hidden = true;
        return;
      }
      box.hidden = false;
      payload.forEach((exe) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "scan-chip";
        btn.textContent = exe;
        btn.addEventListener("click", () => {
          $("input-npi-exe").value = exe;
        });
        box.appendChild(btn);
      });
    });
    await listen("npi-rules", ({ payload }) => {
      renderNpiRules(payload);
    });
    await listen("apps-installed", ({ payload }) => {
      payload.forEach((v, i) => {
        if (state.apps[i]) state.apps[i].installed = v;
      });
      renderAppsList();
    });
  }

  init();
})();
