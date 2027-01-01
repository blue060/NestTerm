(() => {
  let movie = false,
    paused = false,
    started = 0,
    pauseTask;
  let channel,
    stage = 0,
    finish;
  let resizeCalls = 0,
    localStarts = 0;
  const report = (text) =>
    window.webkit.messageHandlers.result.postMessage(text);
  addEventListener("error", (e) => report("FAIL " + e.message));
  addEventListener("unhandledrejection", (e) => report("FAIL " + e.reason));
  const profile = {
    id: "test",
    host: "localhost",
    port: 22,
    user: "test",
    keyPath: "",
    pin: "fixture",
  };
  localStorage.hosts = JSON.stringify([
    {
      ...profile,
      name: "Fixture 长名称测试 · 生产环境华东主节点 01",
      stored: true,
      group: "",
    },
  ]);
  localStorage.setItem('["localhost",22]', profile.pin);
  localStorage.autoRestore = "true";
  if (!localStorage.workspace)
    localStorage.workspace = JSON.stringify({
      views: Array.from({ length: 5 }, (_, i) => ({
        owner: JSON.stringify(profile),
        auto: true,
        stored: true,
        files: i === 4,
      })),
      active: 0,
      second: 1,
      ratio: 55,
      vertical: false,
    });
  const streams = [];
  let resumed = false;
  const second = !!sessionStorage.reloading;
  let inputCalls = 0,
    keys = 0,
    acks = 0,
    ipc = 0,
    reads = 0;
  let forwards = 0;
  let edits = 0;
  const ids = [];
  const sent = [];
  let localAccess = 0;
  let stopped = 0;
  window.__TAURI_INTERNALS__ = {
    transformCallback: () => 1,
    unregisterCallback() {},
    async invoke(cmd, args) {
      ipc++;
      if (cmd === "storage") {
        const r = args.request;
        if (!["FTP", "S3"].includes(r.kind) || r.op !== "list")
          throw Error("unexpected request");
        return r.path
          ? [{ dir: false, name: "hello.txt", size: 3 }]
          : [{ dir: true, name: "demo", size: 0 }];
      }
      if (cmd === "storage_add") {
        if (!args.folder) throw Error("expected recursive upload");
        return [
          ["one", "dir1"],
          ["two", "dir2"],
        ];
      }
      if (cmd === "storage_run") {
        started++;
        args.out.onmessage({
          name: "part",
          size: 20000000,
          offset: 10000000,
          done: 0,
        });
        if (!paused && args.id === "one")
          return new Promise((_, reject) => {
            pauseTask = reject;
          });
        return 2;
      }
      if (cmd === "storage_stop") {
        paused = true;
        pauseTask("已暂停");
        return;
      }
      if (cmd === "pick_wallpaper") {
        if (movie)
          return Uint8Array.from(atob("__VIDEO16__"), (c) => c.charCodeAt(0))
            .buffer;
        const img = document.createElement("canvas");
        img.height = img.width = 32;
        return (
          await new Promise((done) => img.toBlob(done, "image/jpeg"))
        ).arrayBuffer();
      }
      if (cmd === "vnc_open") {
        channel = args.out;
        setTimeout(
          () =>
            channel.onmessage(new TextEncoder().encode("RFB 003.008\n").buffer),
          10,
        );
        return new Promise((resolve) => (finish = resolve));
      }
      if (cmd === "vnc_io") {
        if (args.close) {
          finish();
          return;
        }
        if (!args.data) return;
        const send = (bytes) =>
          setTimeout(() => channel.onmessage(new Uint8Array(bytes).buffer), 10);
        if (!stage) send([1, 1]);
        if (stage === 1) send([0, 0, 0, 0]);
        if (stage === 2)
          send([
            0, 2, 0, 2, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0,
            0, 0, 0, 1, 65,
          ]);
        if (stage >= 3 && stage < 20 && args.data[0] === 3) {
          send([
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            0,
            2,
            0,
            2,
            0,
            0,
            0,
            0,
            ...Array(4).fill([20, 90, 240, 0]).flat(),
          ]);
          stage = 20;
        }
        stage++;
        return;
      }
      if (cmd === "start_forward") {
        forwards++;
        return 52111;
      }
      if (cmd === "stop_forward") {
        forwards--;
        return;
      }
      if (cmd === "external_edit")
        return args.action === "read" ? "test\r\n" : "";
      if (cmd === "edit_remote") {
        if (args.name !== "file3999") throw Error("wrong file");
        if (args.content !== undefined) {
          if (args.original !== "hello\r\n" || args.content !== "test\r\n")
            throw Error("lost CRLF");
          edits++;
        }
        return args.content ?? "hello\r\n";
      }
      if (cmd === "stop_monitor") {
        stopped++;
        return;
      }
      if (cmd === "monitor") {
        args.out.onmessage({
          cpu: 23,
          mem: 100,
          available: 48,
          disk: 100,
          used: 64,
          rx: 1500,
          tx: 2300,
          uptime: 3123212,
          load: 0.38,
        });
        return new Promise(() => {});
      }
      if (cmd === "transfer") {
        if (!second) {
          sessionStorage.reloading = "1";
          location.reload();
          return new Promise(() => {});
        }
        resumed = args.resume === true && args.name === "file0";
        return;
      }
      if (cmd === "local_terminal") {
        localStarts++;
        args.out.onmessage(
          new TextEncoder().encode(
            "\r\n".repeat(args.size[1]) +
            "demo:/opt$ ls\r\n\x1b[1;34m1panel\tSubLedger\r\n3x-ui\tcodex\x1b[0m\r\nLocal fixture ERROR WARN SUCCESS"
          ).buffer,
        );
        return new Promise(() => {});
      }
      if (cmd === "connect") {
        ids.push(args.id);
        streams.push(args.out);
        args.out.onmessage(new ArrayBuffer(1));
        return new Promise(() => {});
      }
      if (cmd === "control") {
        if (args.size) resizeCalls++;
        if (args.data) {
          if (args.data === "pwd\r") {
            sent.push(args.id);
            return;
          }
          inputCalls++;
          keys += (args.data.match(/\x1b\[Z/g) || []).length;
        } else if (!args.size) acks++;
      }
      if (cmd === "browse")
        return {
          path: "/test",
          parent: "/",
          items: Array.from({ length: 4000 }, (_, i) => [
            "file" + i,
            false,
            50,
            420,
          ]),
        };
    },
  };
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  async function until(test) {
    for (let i = 0; i < 500; i++) {
      if (test()) return;
      await wait(20);
    }
    throw Error(
      "timeout " + test + " " + document.body.innerText.slice(0, 300),
    );
  }
  const all = (s) => [...document.querySelectorAll(s)];
  async function stress() {
    if (location.hash === "#desktop") {
      await until(() => document.querySelector(".protocols button"));
      document.querySelector(".protocols button").click();
      await until(() => document.querySelector(".remote form"));
      const input = document.querySelector(".remote form input");
      input.value = "127.0.0.1";
      input.dispatchEvent(new Event("input"));
      await wait(25);
      document.querySelector(".remote .go").click();
      await until(() => {
        const err = document.querySelector(".remote p")?.textContent;
        if (err && !err.includes("正在")) throw Error(err);
        const c = document.querySelector(".vnc-screen canvas");
        return (
          c &&
          c.width === 2 &&
          c.getContext("2d").getImageData(0, 0, 1, 1).data[1] === 90
        );
      });
      const scale = all(".remote button").find(
        (b) => b.innerText === "原始大小",
      );
      scale.click();
      await until(() => scale.innerText === "适应窗口");
      const quality = document.querySelector(".remote select");
      quality.value = "9";
      quality.dispatchEvent(new Event("change"));
      document.querySelector('.remote [title="断开"]').click();
      await until(() => document.querySelector(".remote form"));
      for (const index of [1, 2]) {
        all(".protocols button")[index].click();
        const active = ".remote:not(.parked) ";
        await until(() => document.querySelector(active + "form"));
        for (const element of all(active + "form input")) {
          if (!element.value) {
            element.value = "fixture";
            element.dispatchEvent(new Event("input"));
          }
        }
        await wait(30);
        document.querySelector(active + ".go").click();
        await until(() => document.querySelector(active + ".listing button"));
        document.querySelector(active + ".listing button").click();
        await until(() =>
          document
            .querySelector(active + ".listing")
            ?.innerText.includes("hello.txt"),
        );
        document.querySelector(active + "[title=上级目录]").click();
        await until(() =>
          document
            .querySelector(active + ".listing")
            ?.innerText.includes("demo"),
        );
      }
      document
        .querySelector(".remote:not(.parked) [title=递归上传文件夹]")
        .click();
      const taskButtons = () => all(".transfers button");
      await until(() => taskButtons().some((b) => b.innerText === "暂停"));
      taskButtons()
        .find((b) => b.innerText === "暂停")
        .click();
      await until(
        () =>
          started === 2 && taskButtons().some((b) => b.innerText === "继续"),
      );
      taskButtons()
        .find((b) => b.innerText === "继续")
        .click();
      await until(
        () =>
          started === 3 &&
          all(".transfers span small").filter((s) =>
            s.innerText.includes("2 个文件"),
          ).length === 2,
      );
      window.isTauri = true;
      document.querySelector(".prefs").click();
      await until(() => document.querySelector(".wallbox"));
      document.querySelector(".wallbox").open = true;
      document.querySelector(".wallbox .wall-grid button:last-of-type").click();
      await until(() => document.documentElement.dataset.wall === "image");
      movie = true;
      document.querySelector(".wallbox .wall-grid button:last-of-type").click();
      await until(
        () => document.querySelector("#app > video")?.currentTime > 0.1,
      );
      const video = document.querySelector("#app > video");
      if (!video.muted || !video.loop) throw Error("video audio or loop");
      report(
        "PASS MP4 playback, queue pause/retry, noVNC handshake, framebuffer, disconnect, FTP/S3 tabs and navigation, native wallpaper callback",
      );
      return;
    }
    await until(
      () =>
        streams.length === 4 &&
        all(".pane").length === 2 &&
        all(".entry").length === 300,
    );
    if (!second) {
      const divider = document.querySelector(".divider");
      divider.dispatchEvent(
        new KeyboardEvent("keydown", { key: "ArrowRight" }),
      );
      await wait(50);
      document.querySelector("button[title=上传]").click();
      return;
    }
    await until(() => resumed);
    async function checkGrid(phase) {
      await wait(220);
      const visible = all(".stage > .terminal").filter(t => t.clientWidth);
      if (!visible.length) throw Error("missing terminal " + phase);
      for (const pane of visible) {
        const box = pane.querySelector(".terminal-grid").getBoundingClientRect();
        const screen = pane.querySelector(".xterm-screen").getBoundingClientRect();
        if (!screen.height || screen.bottom > box.bottom + 0.5 || screen.right > box.right + 0.5 ||
            box.bottom - screen.bottom > 68 || box.right - screen.right > 45)
          throw Error(phase + " grid " + JSON.stringify([box.width,box.height,screen.width,screen.height]));
        for (const bar of pane.querySelectorAll(".bar,.findbar"))
          if (bar.scrollWidth > bar.clientWidth + 1) throw Error(phase + " toolbar clipped");
      }
      const footer = document.querySelector("footer");
      if (footer.scrollWidth > footer.clientWidth + 1 || footer.getBoundingClientRect().bottom > innerHeight + 1)
        throw Error(phase + " footer clipped");
    }
    if (!document.querySelector(".divider")?.title.includes("60%"))
      throw Error("split restoration");
    await wait(200);
    const click = (title) =>
      document.querySelector('button[title="' + title + '"]').click();
    if (!document.fonts.check('14px "JetBrains Mono"'))
      throw Error("missing terminal font");
    const row = document.querySelector(".row");
    if (row.scrollWidth > row.clientWidth || row.clientHeight > 28)
      throw Error("host layout");
    click("显示主机地址");
    await until(() => row.clientHeight > 32);
    click("紧凑列表");
    for (const sel of [".row button", ".session-tab"]) {
      document.querySelector(sel).dispatchEvent(
        new MouseEvent("contextmenu", {
          bubbles: true,
          cancelable: true,
          clientX: innerWidth - 1,
          clientY: innerHeight - 1,
        }),
      );
      await until(() => document.querySelector(".term-menu"));
      const menu = document.querySelector(".term-menu");
      if (
        menu.getBoundingClientRect().right > innerWidth ||
        menu.getBoundingClientRect().bottom > innerHeight
      )
        throw Error("menu overflow");
      const key = (k) =>
        document.activeElement.dispatchEvent(
          new KeyboardEvent("keydown", {
            key: k,
            bubbles: true,
            cancelable: true,
          }),
        );
      key("End");
      if (document.activeElement !== menu.querySelector("button:last-child"))
        throw Error("keyboard");
      key("Escape");
      await until(() => !document.querySelector(".term-menu"));
    }
    for (const direction of ["上下", "左右"]) {
      document
        .querySelector('button[title^="' + direction + '分屏"]')
        .dispatchEvent(new MouseEvent("click", { shiftKey: true }));
      await wait(55);
    }
    if (all(".divider").length !== 3 || streams.length !== 4)
      throw Error("nested split remounted sessions");
    await checkGrid("nested");
    document.querySelector('button[title^="左右分屏"]').click();
    await wait(35);
    document.querySelector('button[title^="左右分屏"]').click();
    await until(() => all(".divider").length === 1);
    click("所有标签页");
    await until(() => all(".term-menu button").length === 5);
    all(".term-menu button")[0].click();
    await wait(50);
    click("SFTP 侧栏");
    await until(() => document.querySelector(".docked"));
    const files = document.querySelector(".docked");
    click("服务器监控");
    await until(() =>
      document.querySelector(".vitals")?.textContent.includes("23.0%"),
    );
    if(!document.querySelector("main > .vitals + footer"))throw Error("monitor placement");
    await checkGrid("monitor with SFTP");
    const address = document.querySelector("footer .status-host");
    const original = address.textContent;
    address.textContent = "fixture@" + "long-address-".repeat(30);
    await checkGrid("long address");
    address.textContent = original;
    click("搜索终端");
    await until(() => document.querySelector(".findbar input"));
    await checkGrid("search in split");
    click("关闭搜索");
    await wait(30);
    document.documentElement.dataset.wall="apricot";
    if(getComputedStyle(document.querySelector(".vitals")).backgroundColor!=="rgba(0, 0, 0, 0)")throw Error("monitor blocks background");
    document.documentElement.dataset.wall="none";
    click("交换分屏");
    await until(() => stopped === 1);
    click("交换分屏");
    click("展开双栏");
    await wait(50);
    if (
      files !== document.querySelector(".files") ||
      files.classList.contains("docked")
    )
      throw Error("SFTP remounted");
    window.dispatchEvent(
      new KeyboardEvent("keydown", {
        code: "Digit1",
        key: "1",
        metaKey: true,
        cancelable: true,
      }),
    );
    await until(() => files.classList.contains("docked"));
    const filter = files.querySelectorAll("input[type=search]")[1];
    filter.value = "file3999";
    filter.dispatchEvent(new Event("input"));
    await until(
      () =>
        files.querySelectorAll(".pane")[1].querySelectorAll(".entry").length ===
        1,
    );
    click("远端操作");
    await until(() => document.querySelector(".term-menu"));
    all(".term-menu button")
      .find((b) => b.textContent.includes("编辑文本"))
      .click();
    await until(() => files.querySelector(".editor textarea"));
    const draft = files.querySelector(".editor textarea");
    const external = files.querySelector(".editor .tools-row button");
    external.click();
    await until(() => draft.readOnly && !external.disabled);
    external.click();
    await until(() => !draft.readOnly && draft.value === "test\n");
    files.querySelector(".editor .primary").click();
    await until(() => edits === 1 && !files.querySelector(".editor"));
    filter.value = "";
    filter.dispatchEvent(new Event("input"));
    click("隐藏文件侧栏");
    await wait(50);
    document
      .querySelector(".shell")
      .dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, cancelable: true }),
      );
    await until(() => document.querySelector(".term-menu"));
    document.querySelector(".term-menu button:last-child").click();
    await until(() => document.querySelector(".preferences"));
    const theme = document.querySelector(".look select");
    if (theme.options.length !== 27) throw Error("palette count");
    for (const name of ["GitHub Dark", "Octocat Dark", "GitHub Light", "Dracula", "Graphite"]) {
      theme.value = name;
      theme.dispatchEvent(new Event("change"));
      await wait(45);
      if (name.endsWith(" Dark")) {
        document.documentElement.dataset.wall = "london";
        if (getComputedStyle(document.querySelector(".shell")).backgroundColor !== "rgb(16, 18, 22)")
          throw Error("wallpaper changed terminal background");
        document.documentElement.dataset.wall = "none";
      }
      if (
        document.querySelector(".shell").style.background !==
        getComputedStyle(document.documentElement)
          .getPropertyValue("--base")
          .trim()
          .replace(
            /^#([a-f0-9]{6})$/i,
            (_, hex) =>
              "rgb(" +
              hex
                .match(/../g)
                .map((n) => parseInt(n, 16))
                .join(", ") +
              ")",
          )
      )
        throw Error("theme");
    }
    for (const i of [1, 2, 0]) {
      all(".scheme button")[i].click();
      await wait(50);
      const expected =
        i === 1
          ? "light"
          : i === 2
            ? "dark"
            : window.matchMedia("(prefers-color-scheme: dark)").matches
              ? "dark"
              : "light";
      if (expected === "light") {
        const rgb = getComputedStyle(row)
          .backgroundColor.match(/\d+/g)
          .map(Number);
        if (rgb[0] > 190 && rgb[1] > 190 && rgb[2] > 190)
          throw Error("selected host contrast");
      }
      if (document.documentElement.dataset.scheme !== expected)
        throw Error("app theme");
    }
    const face = all(".look select")[1];
    for (const value of ["serif", "rounded"]) {
      face.value = value;
      face.dispatchEvent(new Event("change"));
      await wait(40);
      for (const selector of [
        ".look label",
        "aside .row button",
        ".session-tab",
        ".search input",
        ".categories button",
      ]) {
        const el = document.querySelector(selector);
        if (
          !getComputedStyle(el).fontFamily.includes(
            value === "serif" ? "Songti" : "rounded",
          )
        )
          throw Error("typeface " + selector);
      }
    }
    const weight = all(".look select")[2];
    for (const value of ["400", "600", "500"]) {
      weight.value = value;
      weight.dispatchEvent(new Event("change"));
      await wait(35);
      if (
        getComputedStyle(document.querySelector(".look label")).fontWeight !==
        value
      )
        throw Error("ui weight");
    }
    const walls = document.querySelector(".wallbox");
    walls.open = true;
    if(new Set(all(".wall-grid button:not(.choose-wall)").map(x=>x.offsetHeight)).size!==1)throw Error("uneven wallpaper grid")
    for (const scene of ["cottage","london","apricot","fuji"]){
      walls.querySelector("."+scene).click()
      await until(()=>document.documentElement.dataset.wall===scene)



      for(const [element,pseudo] of [[walls.querySelector(".wall-thumb"),null],[walls.querySelector(".wall-sample"),"::before"],[document.querySelector("#app"),"::before"]]){
        if(!getComputedStyle(element,pseudo).backgroundImage.includes("linear-gradient"))throw Error("missing preset "+scene)
      }
    }
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 4;
    const blob = await new Promise((done) => canvas.toBlob(done, "image/png"));
    const file = walls.querySelector("input[type=file]");
    const image = new File([blob], "test.png", { type: "image/png" });
    Object.defineProperty(file, "files", {
      value: [image],
      configurable: true,
    });
    file.dispatchEvent(new Event("change"));
    await until(() => {
      if (walls.lastElementChild.textContent.match(/Error|不可用|以内|万像素/))
        throw Error(walls.lastElementChild.textContent);
      return document.documentElement.dataset.wall === "image";
    });
    if (
      !getComputedStyle(
        document.querySelector("#app"),
        "::before",
      ).backgroundImage.includes("blob:")
    )
      throw Error("missing wallpaper");
    walls.open=false;
    if(!getComputedStyle(walls.querySelector(".wall-thumb")).backgroundImage.includes("blob:")||!walls.querySelector(".wall-thumb").offsetWidth)throw Error("collapsed thumbnail");
    walls.open=true;
    const feather = walls.querySelectorAll("input[type=range]")[1];
    feather.value = "28";
    feather.dispatchEvent(new Event("input"));
    await wait(35);
    if (
      document.documentElement.style.getPropertyValue("--feather") !== "28%" ||
      getComputedStyle(document.querySelector("aside")).backgroundColor !==
        "rgba(0, 0, 0, 0)"
    )
      throw Error("sidebar wallpaper or feather");
    Array.from(walls.querySelectorAll("button"))
      .find((b) => b.textContent.includes("移除副本"))
      .click();
    await until(() => document.documentElement.dataset.wall === "none");
    walls.open = false;
    const categories = all(".categories button");
    if (categories.length !== 8) throw Error("settings navigation");
    categories[2].click();
    await until(() => all(".key-list kbd").length >= 8);
    categories[3].click();
    await until(() => document.querySelector(".preferences .choice"));
    categories[1].click();
    await until(() => document.querySelector(".preview"));
    const size = all(".look select")[1];
    for (const pt of [18, 32, 14]) {
      size.value = String(pt);
      size.dispatchEvent(new Event("change"));
      await checkGrid("font " + pt);
      await wait(50);
      if (document.querySelector(".preview").style.fontSize !== pt + "px")
        throw Error("font size");
    }
    document.querySelector(".preferences .primary").click();
    window.dispatchEvent(
      new KeyboardEvent("keydown", {
        code: "KeyP",
        key: "p",
        shiftKey: true,
        metaKey: true,
        cancelable: true,
      }),
    );
    await until(() => document.querySelector(".snippets"));
    await checkGrid("commands");
    const custom = document.querySelector(".sendline input");
    custom.value = "ls -lah";
    custom.dispatchEvent(new Event("input"));
    await wait(20);
    click("保存命令");
    await until(() =>
      document.querySelector(".snippets button[title='ls -lah']"),
    );
    if (sent.length || inputCalls) throw Error("saving a command sent input");
    click("关闭输入栏");
    await wait(25);
    click("打开同步输入");
    await until(() => all(".targets input").length === 4);
    all(".targets input")[0].click();
    await wait(20);
    all(".targets input")[2].click();
    const line = document.querySelector(".sendline input");
    line.value = "pwd";
    line.dispatchEvent(new Event("input"));
    await wait(20);
    document.querySelector(".sendline button").click();
    await until(() => sent.length === 2);
    if (new Set(sent).size !== 2 || sent[0] !== ids[0] || sent[1] !== ids[2])
      throw Error("duplicate dispatch");
    click("关闭输入栏");
    await wait(100);
    streams[0].onmessage(new TextEncoder().encode("needle needle\r\n").buffer);
    await wait(70);
    click("搜索终端");
    await until(() => document.querySelector(".findbar input"));
    const search = document.querySelector(".findbar input");
    search.value = "needle";
    search.dispatchEvent(new Event("input"));
    await until(() =>
      document.querySelector(".findbar small").textContent.includes("/ 2"),
    );
    click("上一处");
    click("关闭搜索");
    await wait(80);
    click("本地端口转发");
    await until(() => document.querySelector(".terminal form .primary"));
    document.querySelector(".terminal form .primary").click();
    await until(() =>
      document.querySelector(".terminal form b")?.textContent.includes("52111"),
    );
    all(".terminal form button")
      .find((b) => b.textContent.includes("停止转发"))
      .click();
    await until(() => forwards === 0);
    document.querySelector(".terminal form header button").click();
    await wait(60);
    resizeCalls = 0;
    const start = performance.now();
    let obscured = document.hidden;
    document.addEventListener("visibilitychange", () => {
      obscured ||= document.hidden;
    });
    let phase = "tabs",
      batchIndex = 0;
    const samples = { tabs: [], split: [], files: [], drag: [] };
    let worst = "";
    let previous = start,
      gap = 0;
    const ticker = setInterval(() => {
      const now = performance.now();
      samples[phase].push(now - previous);
      if (now - previous > gap) worst = phase + "-" + batchIndex;
      gap = Math.max(gap, now - previous);
      previous = now;
    }, 16);
    const data = new TextEncoder().encode(
      "NestTerm 0123456789 abcdefghijklmnopqrstuvwxyz\r\n".repeat(256),
    );
    const tabs = all(".session-tab").slice(0, 5);
    const input = document.querySelector(".xterm-helper-textarea");
    for (let batch = 0; batch < 512; batch++) {
      batchIndex = batch;
      phase = batch % 8 < 2 ? "split" : "tabs";
      for (const stream of streams) stream.onmessage(data.buffer);
      for (let k = 0; k < 32; k++)
        for (const type of ["keydown", "keyup"]) {
          input.dispatchEvent(
            new KeyboardEvent(type, {
              key: "Tab",
              code: "Tab",
              keyCode: 9,
              which: 9,
              shiftKey: true,
              bubbles: true,
              cancelable: true,
            }),
          );
        }
      tabs[batch % 4].click();
      if (batch % 8 === 0)
        document
          .querySelector(
            'button[title^="' + (batch % 16 ? "左右" : "上下") + '分屏"]',
          )
          .click();
      await wait(12);
    }
    await until(() => acks >= 2053);
    await until(() => keys >= 16384);
    phase = "files";
    tabs[4].click();
    await wait(200);
    const panes = all(".pane");
    phase = "drag";
    const before = ipc;
    for (let i = 0; i < 96000; i++) {
      const e = new Event("dragover", { bubbles: true, cancelable: true });
      Object.defineProperty(e, "dataTransfer", {
        get() {
          if (i % 2 === 0) localAccess++;
          return {
            get files() {
              reads++;
              return [];
            },
          };
        },
      });
      panes[i % 2].dispatchEvent(e);
      if (i % 200 === 199) await wait(1);
    }
    clearInterval(ticker);
    const stats = {
      stopped,
      obscured,
      localAccess,
      edits,
      dispatch: sent.length,
      resumed,
      bytes: data.length * 2048,
      acks,
      keys,
      inputCalls,
      drag: 96000,
      reads,
      hoverIPC: ipc - before,
      resizeCalls,
      worst,
      phases: Object.fromEntries(
        Object.entries(samples).map(([k, v]) => {
          v.sort((a, b) => a - b);
          return [
            k,
            [
              v.length,
              Math.round(v[Math.floor(v.length * 0.95)]),
              Math.round(v.at(-1)),
            ],
          ];
        }),
      ),
      maxTickGap: Math.round(gap),
      elapsed: Math.round(performance.now() - start),
    };
    tabs[0].click();
    await wait(300);
    const shown = all(".stage > .terminal").filter(
      (el) => el.getBoundingClientRect().width,
    );
    if (
      !shown.length ||
      shown.some((el) => {
        const box = el.querySelector(".shell").getBoundingClientRect();
        const screen = el
          .querySelector(".xterm-screen")
          .getBoundingClientRect();
        return (
          screen.width <= 0 ||
          screen.right > box.right - 11 ||
          screen.bottom > box.bottom - 11 ||
          screen.bottom > document.querySelector("footer").getBoundingClientRect().top - 11 ||
          screen.width < box.width - 65
        );
      })
    )
      throw Error("terminal did not settle");
    stats.settled = true;
    click("快速操作");
    await until(() => document.querySelector(".launcher input"));
    const finder = document.querySelector(".launcher input");
    finder.value = "本地终端";
    finder.dispatchEvent(new Event("input"));
    await wait(25);
    finder.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
    );
    await until(
      () =>
        localStarts === 1 &&
        document
          .querySelector(".session-tab.on")
          ?.textContent.includes("本地终端"),
    );
    if (localStorage.workspace.includes('"owner":"local"'))
      throw Error("local process restored");
    const localRows = () => Array.from(all(".terminal").at(-1).querySelectorAll(".xterm-rows > div"));
    await until(() => localRows().some(row => row.textContent.includes("SUCCESS")));
    const last = localRows().slice(-4);
    const column = (row, text) => {
      const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) {
        const index = walker.currentNode.textContent.indexOf(text);
        if (index < 0) continue;
        const range = document.createRange();
        range.setStart(walker.currentNode, index);
        range.setEnd(walker.currentNode, index + 1);
        return range.getBoundingClientRect().left;
      }
      throw Error("column missing " + text);
    };
    if (Math.abs(column(last[1], "S") - column(last[2], "c")) > 1)
      throw Error("tab stops misaligned");
    if (!last[0].textContent.includes("ls") || !last[1].textContent.startsWith("1panel") ||
        !last[2].textContent.startsWith("3x-ui") ||
        last[3].getBoundingClientRect().bottom > document.querySelector("footer").getBoundingClientRect().top - 10)
      throw Error("ls grid or last row clipped");
    stats.lastRowVisible = true;
    const press = (label) => {
      const b = all(".studio button").find(
        (el) => el.textContent.trim() === label,
      );
      if (!b) throw Error(label);
      b.click();
    };
    click("关键词高亮");
    await until(() => document.querySelector(".studio"));
    press("添加日志示例");
    await wait(25);
    press("应用到全部终端");
    await until(
      () =>
        all(".terminal").at(-1).querySelectorAll(".xterm-decoration").length >=
        3,
    );
    click("命令宏");
    await until(() => document.querySelector(".studio"));
    press("开始录制");
    await until(() => document.querySelector(".stop-macro"));
    const oldKeys = keys;
    all(".xterm-helper-textarea")
      .at(-1)
      .dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "Tab",
          code: "Tab",
          keyCode: 9,
          which: 9,
          shiftKey: true,
          bubbles: true,
          cancelable: true,
        }),
      );
    await until(() => keys === oldKeys + 1);
    document.querySelector(".stop-macro").click();
    await until(() =>
      document.querySelector(".studio textarea")?.value.includes("[Z"),
    );
    press("回放");
    await until(() => keys === oldKeys + 2);
    stats.recordedAndReplayed = true;
    stats.highlights = 3;
    click("终端日志");
    await until(() => document.querySelector(".launcher textarea"));
    report(
      (stats.keys === 16384 && !localAccess && !reads && stats.hoverIPC === 0
        ? "PASS "
        : "FAIL ") + JSON.stringify(stats),
    );
  }
  addEventListener("load", () => stress().catch((e) => report("FAIL " + e)));
})();
