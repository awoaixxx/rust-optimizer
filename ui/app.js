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
    hogItems: [],
    hogChecked: new Set(),
    running: false,
    activeJob: null,
    steps: [],
    stepChecked: [],
    nvidiaChecked: true,
    apps: [],
    appChecked: [],
    appSilent: true,
    appFilter: "",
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

  const MAX_UI_LOG_LINES = 1000;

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
    while (view.childElementCount > MAX_UI_LOG_LINES) {
      view.removeChild(view.firstElementChild);
    }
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

  function openToolView(toolId) {
    const hub = $("tools-hub");
    const detail = $("tool-detail");
    const titles = {
      bsod: "蓝屏分析",
      clean: "系统垃圾清理与文件夹迁移",
      nvidia: "N 卡相关",
      dx: "运行库强制修复",
      taskbar: "透明任务栏",
      uninstall: "软件强行卸载",
    };
    if (!toolId) {
      hub.hidden = false;
      detail.hidden = true;
      return;
    }
    hub.hidden = true;
    detail.hidden = false;
    $("tool-detail-title").textContent = titles[toolId] || "工具详情";
    document.querySelectorAll(".tool-panel").forEach((el) => {
      el.hidden = el.dataset.toolPanel !== toolId;
    });
    if (toolId === "nvidia") {
      $("input-npi-exe").dispatchEvent(new Event("focus"));
      if ($("rec-current").textContent.includes("检测中")) {
        invoke("rec_refresh");
      }
    }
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
        state.activeJob = "opt";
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

      if (i === 10) {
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
    const q = (state.appFilter || "").trim().toLowerCase();
    state.apps.forEach((a, i) => {
      if (q && !a.name.toLowerCase().includes(q)) return;
      const row = document.createElement("div");
      row.className = "app-row";

      const img = document.createElement("img");
      img.className = "app-icon";
      img.src = a.icon;
      img.alt = a.name;
      img.onerror = () => {
        const fb = document.createElement("div");
        fb.className = "app-icon-fallback";
        fb.textContent = a.name.slice(0, 1);
        img.replaceWith(fb);
      };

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
        state.activeJob = "apps";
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
    const list = rules || [];
    $("btn-npi-tab-rules").textContent = `已配置规则 (${list.length})`;
    const box = $("npi-rules");
    box.innerHTML = "";
    if (list.length === 0) {
      const hint = document.createElement("div");
      hint.className = "rule-item";
      hint.style.color = "var(--ink-muted)";
      hint.textContent = "暂无已配置的覆盖层规则";
      box.appendChild(hint);
      return;
    }
    list.forEach((r) => {
      const item = document.createElement("div");
      item.className = "rule-item";
      const left = document.createElement("span");
      left.textContent = r.exe;
      const right = document.createElement("span");
      right.textContent = r.mode;
      item.append(left, right);
      item.addEventListener("click", () => {
        $("input-npi-exe").value = r.exe;
        $("input-npi-exe").dispatchEvent(new Event("input"));
      });
      box.appendChild(item);
    });
  }

  function updateCleanMigBtn() {
    const n = state.hogChecked.size;
    $("btn-clean-mig-go").textContent = `一键迁移 (${n})`;
  }

  function renderCleanHogs(items) {
    if (items !== undefined) {
      state.hogItems = items || [];
      state.hogChecked.clear();
    }
    const list = state.hogItems || [];
    updateCleanMigBtn();
    const box = $("clean-hog-list");
    box.innerHTML = "";
    if (list.length === 0) {
      const hint = document.createElement("div");
      hint.className = "rule-item";
      hint.style.color = "var(--ink-muted)";
      hint.textContent = "勾选上方盘符后点击「文件排查」或「扫描软件」";
      box.appendChild(hint);
      return;
    }
    let activePanel = null;
    list.forEach((it) => {
      const item = document.createElement("div");
      item.className = "rule-item";
      item.title = it.src;

      const left = document.createElement("div");
      left.className = "hog-left";
      const chk = document.createElement("input");
      chk.type = "checkbox";
      chk.className = "hog-chk";
      chk.disabled = !!it.is_junction;
      chk.checked = !it.is_junction && state.hogChecked.has(it.src);
      chk.addEventListener("click", (e) => e.stopPropagation());
      chk.addEventListener("change", () => {
        if (chk.checked) {
          state.hogChecked.add(it.src);
        } else {
          state.hogChecked.delete(it.src);
        }
        updateCleanMigBtn();
      });
      const lbl = document.createElement("span");
      lbl.textContent = it.name;
      left.append(chk, lbl);

      const right = document.createElement("span");
      if (it.is_junction) {
        right.classList.add("status-green");
        right.textContent = `已连接 → ${it.target}`;
      } else {
        right.textContent = it.size_mb >= 1024
          ? `${(it.size_mb / 1024).toFixed(1)} GB`
          : `${it.size_mb} MB`;
        if (it.size_mb >= 5120) right.classList.add("status-red");
      }
      item.append(left, right);

      const panel = document.createElement("div");
      panel.className = "mig-actions";
      panel.hidden = true;

      const pathHint = document.createElement("span");
      pathHint.className = "mig-path-hint";
      pathHint.textContent = it.src;
      pathHint.title = it.src;

      const openBtn = document.createElement("button");
      openBtn.type = "button";
      openBtn.className = "glass-btn xs-btn";
      openBtn.textContent = "打开";
      openBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        invoke("open_folder", { path: it.src });
      });

      panel.append(pathHint, openBtn);
      item.addEventListener("click", () => {
        const willOpen = panel.hidden;
        if (activePanel && activePanel !== panel) {
          activePanel.hidden = true;
        }
        panel.hidden = !willOpen;
        activePanel = willOpen ? panel : null;
      });
      box.append(item, panel);
    });
  }

  function wireEvents() {
    // Nav
    document.querySelectorAll(".nav-item").forEach((btn) => {
      btn.addEventListener("click", () => switchPage(btn.dataset.page));
    });
    document.querySelectorAll(".tool-tile").forEach((tile) => {
      tile.addEventListener("click", () => openToolView(tile.dataset.tool));
    });
    $("btn-tool-back").addEventListener("click", () => openToolView(null));

    // Window buttons
    $("btn-min").addEventListener("click", () => appWindow.minimize());
    $("btn-close").addEventListener("click", () => appWindow.close());
    $("btn-settings").addEventListener("click", () => setDrawerOpen(!state.settingsOpen));
    $("btn-drawer-close").addEventListener("click", () => setDrawerOpen(false));
    $("drawer-veil").addEventListener("click", () => {
      setDrawerOpen(false);
    });

    // Optimize Hero CTA
    $("btn-start").addEventListener("click", () => {
      if (state.running) return;
      const steps = state.stepChecked.map((on, i) => (on ? i : -1)).filter((i) => i >= 0);
      state.activeJob = "opt";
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
      state.stepChecked = state.steps.map((s) => s.category === 0 || s.category === 1);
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
    $("input-apps-search").addEventListener("input", (e) => {
      state.appFilter = e.target.value;
      renderAppsList();
    });
    $("btn-apps-batch").addEventListener("click", () => {
      if (state.running) return;
      const indices = state.appChecked.map((on, i) => (on ? i : -1)).filter((i) => i >= 0);
      state.activeJob = "apps";
      invoke("run_apps_install", { indices, silent: state.appSilent });
    });

    // Tools controls
    $("btn-repo").addEventListener("click", () => invoke("open_repo_url"));
    $("btn-bsod-scan").addEventListener("click", () => invoke("bsod_scan"));
    $("btn-bsod-open").addEventListener("click", () => invoke("open_minidump"));
    $("btn-dx-smart-repair").addEventListener("click", () => {
      const el = $("dx-status");
      el.classList.remove("status-green");
      el.textContent = "正在极速校验 DX 与 VC++ DLL 并修复缺失/异常项…";
      invoke("dx_smart_repair");
    });
    $("btn-dx-full-repair").addEventListener("click", () => {
      const el = $("dx-status");
      el.classList.remove("status-green");
      el.textContent = "正在后台下载官方完整版 DirectX 并全量重装修复 VC++ 与 DX…";
      invoke("dx_full_repair");
    });
    $("btn-sfc-repair").addEventListener("click", () => {
      const el = $("dx-status");
      el.classList.remove("status-green");
      el.textContent = "正在执行系统文件扫描与修复 (sfc /scannow)…";
      invoke("sfc_repair");
    });
    $("btn-nv-panel-repair").addEventListener("click", () => {
      const el = $("nv-misc-status");
      el.classList.remove("status-green");
      el.textContent = "正在静默检测并修复 NVIDIA 控制面板…";
      invoke("nv_panel_repair");
    });
    $("btn-ddu-launch").addEventListener("click", () => {
      const el = $("nv-misc-status");
      el.classList.remove("status-green");
      el.textContent = "正在释放并启动 DDU v18.1.6.4…";
      invoke("ddu_launch");
    });
    $("btn-tb-launch").addEventListener("click", () => {
      const el = $("tb-status");
      el.classList.remove("status-green");
      el.textContent = "正在释放并启动透明任务栏…";
      invoke("tb_launch");
    });
    $("btn-tb-stop").addEventListener("click", () => invoke("tb_stop"));
    $("btn-tb-dir").addEventListener("click", () => invoke("tb_open_dir"));
    $("btn-hibit-launch").addEventListener("click", () => {
      const el = $("hibit-status");
      el.classList.remove("status-green");
      el.textContent = "正在准备并启动 HiBit Uninstaller v4.0.10…";
      invoke("hibit_launch");
    });
    $("btn-clean-fast").addEventListener("click", () => {
      const el = $("clean-status");
      el.classList.remove("status-green");
      el.textContent = "后台静默清理缓存中…";
      invoke("clean_system_cache", { deep: false });
    });
    $("btn-clean-deep").addEventListener("click", () => {
      const el = $("clean-status");
      el.classList.remove("status-green");
      el.textContent = "后台静默深度清理中（可同时使用文件排查）…";
      invoke("clean_system_cache", { deep: true });
    });
    $("btn-scan-c-hogs").addEventListener("click", () => {
      const drives = Array.from(
        document.querySelectorAll('#clean-drive-checks input[type="checkbox"]:checked')
      ).map((el) => el.value);
      if (drives.length === 0) {
        const el = $("clean-status");
        el.classList.remove("status-green");
        el.textContent = "请至少勾选一个要排查的盘符";
        return;
      }
      const el = $("clean-status");
      el.classList.remove("status-green");
      el.textContent = `正在排查 ${drives.join(" ")} 盘大文件夹…`;
      invoke("scan_c_bloated", { drives });
    });
    $("btn-scan-c-apps").addEventListener("click", () => {
      const el = $("clean-status");
      el.classList.remove("status-green");
      el.textContent = "正在扫描 C 盘可迁移软件目录…";
      invoke("migrate_scan");
    });
    $("btn-clean-select-all").addEventListener("click", () => {
      const selectable = (state.hogItems || []).filter((it) => !it.is_junction);
      if (selectable.length === 0) return;
      const allSelected = selectable.every((it) => state.hogChecked.has(it.src));
      if (allSelected) {
        state.hogChecked.clear();
      } else {
        selectable.forEach((it) => state.hogChecked.add(it.src));
      }
      renderCleanHogs();
    });
    $("btn-clean-mig-dest").addEventListener("click", async () => {
      const dir = await invoke("pick_folder_dialog", { title: "选择清理迁移目标父目录" });
      if (dir) $("input-clean-mig-dest").value = dir;
    });
    $("btn-clean-mig-go").addEventListener("click", () => {
      const srcs = Array.from(state.hogChecked);
      invoke("migrate_folders_batch", {
        srcs,
        destParent: $("input-clean-mig-dest").value,
      });
    });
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
      if (exe) {
        $("input-npi-exe").value = exe;
        $("input-npi-exe").dispatchEvent(new Event("input"));
      }
    });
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

    let npiScannedList = [];
    let npiLoaded = false;
    const npiInput = $("input-npi-exe");
    const npiPickList = $("npi-pick-list");

    function renderNpiPickList(query) {
      npiPickList.innerHTML = "";
      if (!npiLoaded) {
        const hint = document.createElement("div");
        hint.className = "rule-item";
        hint.style.color = "var(--ink-muted)";
        hint.textContent = "正在加载 NVIDIA 配置文件列表…";
        npiPickList.appendChild(hint);
        return;
      }
      if (!npiScannedList || npiScannedList.length === 0) {
        const hint = document.createElement("div");
        hint.className = "rule-item";
        hint.style.color = "var(--ink-muted)";
        hint.textContent = "未检测到 NVIDIA 配置文件（可能未安装 NVIDIA 驱动）";
        npiPickList.appendChild(hint);
        return;
      }
      const q = (query || "").trim().toLowerCase();
      const matched = q ? npiScannedList.filter((name) => name.toLowerCase().includes(q)) : npiScannedList;
      if (matched.length === 0) {
        const empty = document.createElement("div");
        empty.className = "rule-item";
        empty.style.color = "var(--ink-muted)";
        empty.textContent = "无匹配项";
        npiPickList.appendChild(empty);
        return;
      }
      const slice = matched.slice(0, 200);
      const frag = document.createDocumentFragment();
      slice.forEach((name) => {
        const item = document.createElement("div");
        item.className = "rule-item";
        item.textContent = name;
        item.addEventListener("click", () => {
          npiInput.value = name;
          refreshNpiStatus();
        });
        frag.appendChild(item);
      });
      npiPickList.appendChild(frag);
      if (matched.length > slice.length) {
        const hint = document.createElement("div");
        hint.className = "rule-item";
        hint.style.color = "var(--ink-muted)";
        hint.textContent = `共 ${matched.length} 项，继续输入关键字缩小范围…`;
        npiPickList.appendChild(hint);
      }
    }

    async function ensureNpiProfilesLoaded() {
      if (npiLoaded && npiScannedList.length > 0) return;
      try {
        const list = await invoke("get_npi_profiles");
        if (Array.isArray(list)) npiScannedList = list;
      } catch {}
      npiLoaded = true;
    }

    async function refreshNpiStatus() {
      const el = $("npi-status");
      el.classList.remove("status-red", "status-green");
      const name = npiInput.value.trim();
      if (!name) {
        el.textContent = "当前状态：未选择程序";
        return;
      }
      try {
        const text = await invoke("npi_query_status", { name });
        if (text.includes("禁用")) {
          el.classList.add("status-red");
        } else if (text.includes("允许")) {
          el.classList.add("status-green");
        }
        el.textContent = text;
      } catch {}
    }

    function setNpiTab(tab) {
      const isPick = tab === "pick";
      $("btn-npi-tab-pick").classList.toggle("active-tab", isPick);
      $("btn-npi-tab-rules").classList.toggle("active-tab", !isPick);
      $("npi-pick-list").hidden = !isPick;
      $("npi-rules").hidden = isPick;
    }

    $("btn-npi-tab-pick").addEventListener("click", () => setNpiTab("pick"));
    $("btn-npi-tab-rules").addEventListener("click", () => setNpiTab("rules"));

    let npiDebounceTimer = null;
    npiInput.addEventListener("focus", async () => {
      await ensureNpiProfilesLoaded();
      renderNpiPickList(npiInput.value);
    });
    npiInput.addEventListener("input", () => {
      clearTimeout(npiDebounceTimer);
      npiDebounceTimer = setTimeout(async () => {
        refreshNpiStatus();
        await ensureNpiProfilesLoaded();
        renderNpiPickList(npiInput.value);
      }, 150);
    });

    // 先注册所有事件监听器，再请求初始状态，防止后台探测线程比前端 listen 更快而丢失事件
    await listen("ui-log", ({ payload }) => {
      appendLog(payload.ts, payload.text, payload.level);
    });
    await listen("job-progress", ({ payload }) => {
      state.running = true;
      state.baseLabel = payload.label;
      const pct = payload.total > 0 ? Math.max(6, Math.round((payload.done / payload.total) * 100)) : 20;
      const stepText = `${Math.min(payload.done + 1, Math.max(1, payload.total))}/${Math.max(1, payload.total)}`;
      $("global-progress").hidden = false;
      $("global-progress-bar").style.width = `${pct}%`;
      if (state.activeJob === "opt") {
        $("hero-progress").hidden = false;
        $("hero-progress-bar").style.width = `${pct}%`;
        $("hero-label").textContent = stepText;
        $("btn-start").classList.add("running");
        $("hero-caption").textContent = payload.label;
      } else if (state.activeJob === "apps") {
        $("btn-apps-batch").textContent = stepText;
      }
      setStatus(payload.label, "running");
    });
    await listen("sub-progress", ({ payload }) => {
      if (!state.running) return;
      const pct = Math.max(4, Math.min(100, Number(payload) || 0));
      $("global-progress").hidden = false;
      $("global-progress-bar").style.width = `${pct}%`;
      const base = state.baseLabel || "正在启用";
      setStatus(`${base} · ${pct}%`, "running");
      if (state.activeJob === "opt") {
        $("hero-progress").hidden = false;
        $("hero-progress-bar").style.width = `${pct}%`;
        $("hero-caption").textContent = `${base} · ${pct}%`;
      }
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
      state.activeJob = null;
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
    await listen("dx-status", ({ payload }) => {
      const el = $("dx-status");
      el.classList.add("status-green");
      el.textContent = payload;
    });
    await listen("nv-misc-status", ({ payload }) => {
      const el = $("nv-misc-status");
      el.classList.toggle("status-green", String(payload).startsWith("✔"));
      el.textContent = payload;
    });
    await listen("tb-status", ({ payload }) => {
      const el = $("tb-status");
      el.classList.toggle("status-green", String(payload).startsWith("✔"));
      el.textContent = payload;
    });
    await listen("hibit-status", ({ payload }) => {
      const el = $("hibit-status");
      el.classList.toggle("status-green", String(payload).startsWith("✔"));
      el.textContent = payload;
    });
    await listen("clean-status", ({ payload }) => {
      const el = $("clean-status");
      el.classList.add("status-green");
      el.textContent = payload;
      if (String(payload).includes("释放约")) {
        $("bsod-status").textContent = "缓存/转储可能已清理，点击「蓝屏分析」重新扫描";
      }
    });
    await listen("clean-hogs", ({ payload }) => {
      renderCleanHogs(payload);
    });
    await listen("clean-hog-migrated", ({ payload }) => {
      const [src] = payload || [];
      if (!src) return;
      state.hogChecked.delete(src);
      state.hogItems = (state.hogItems || []).filter(
        (it) => it.src.toLowerCase() !== src.toLowerCase()
      );
      renderCleanHogs();
    });
    await listen("rec-path", ({ payload }) => {
      $("rec-current").textContent = payload;
      if (/^[A-Za-z]:\\/.test(payload)) {
        $("input-rec-path").value = payload;
      }
    });
    await listen("npi-scanned", ({ payload }) => {
      npiScannedList = Array.isArray(payload) ? payload : [];
      npiLoaded = true;
      renderNpiPickList(npiInput.value);
    });
    await listen("npi-rules", ({ payload }) => {
      renderNpiRules(payload);
      refreshNpiStatus();
    });
    await listen("migrate-dest", ({ payload }) => {
      if (payload && !$("input-clean-mig-dest").value) {
        $("input-clean-mig-dest").value = payload;
      }
    });
    await listen("apps-installed", ({ payload }) => {
      payload.forEach((v, i) => {
        if (state.apps[i]) state.apps[i].installed = v;
      });
      renderAppsList();
    });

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
    if (/^[A-Za-z]:\\/.test(data.rec_current_path) && !$("input-rec-path").value) {
      $("input-rec-path").value = data.rec_current_path;
    }
    if (data.migrate_dest && !$("input-clean-mig-dest").value) {
      $("input-clean-mig-dest").value = data.migrate_dest;
    }
    renderOptList();
    renderAppsList();
    renderNpiRules(data.npi_rules);
    const driveBox = $("clean-drive-checks");
    driveBox.innerHTML = "";
    const driveTitle = document.createElement("span");
    driveTitle.textContent = "排查盘符：";
    driveBox.appendChild(driveTitle);
    (data.fixed_drives || ["C:"]).forEach((drv) => {
      const lbl = document.createElement("label");
      lbl.className = "drive-chk-label";
      const chk = document.createElement("input");
      chk.type = "checkbox";
      chk.value = drv;
      chk.checked = drv.toUpperCase() === "C:";
      const txt = document.createElement("span");
      txt.textContent = drv;
      lbl.append(chk, txt);
      driveBox.appendChild(lbl);
    });
    renderCleanHogs([]);

    const now = new Date().toTimeString().slice(0, 8);
    appendLog(now, `日志路径: ${data.log_path}`, "info");
  }

  init();
})();
