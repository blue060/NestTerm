// Production UI in a disposable Edge profile. Only the SSH transport is simulated.
import { preview } from "vite";
import { createRequire } from "node:module";
import assert from "node:assert/strict";
const { chromium } = createRequire(import.meta.url)("playwright-core");
const browser = await chromium.launch({ channel: process.platform === "win32" ? "msedge" : "chrome" });
const server = await preview({ preview: { host: "127.0.0.1", port: 0 } });
try {
  for (const [theme, size, scale] of [["GitHub Dark", 14, 1], ["Octocat Dark", 18, 1.25], ["GitHub Dark", 32, 1.5]]) {
    const page = await browser.newPage({ deviceScaleFactor: scale });
    page.on("pageerror", e => console.error(e.message));
    await page.addInitScript(({theme, size}) => {
      localStorage.appearance = JSON.stringify({mode:"custom", name:theme, wall:"london", wallTerminal:true, size});
      const profile = {id:"demo",host:"localhost",port:22,user:"fixture",keyPath:"",pin:"test"};
      localStorage.hosts = JSON.stringify([{...profile,name:"Demo",stored:true}]);
      localStorage.setItem('["localhost",22]',"test");
      localStorage.autoRestore = "true";
      localStorage.workspace = JSON.stringify({active:0,views:[{owner:JSON.stringify(profile),auto:true,stored:true,files:false}]});
      window.__TAURI_INTERNALS__ = {
        transformCallback:()=>1, unregisterCallback(){},
        async invoke(op, args) {
          if (op === "storage_restore") return [[],0];
          if (op === "connect") {
            window.stream = args.out;
            window.grid = args.size;
            args.out.onmessage(new ArrayBuffer(1));
            return new Promise(()=>{});
          }
          if (op === "control" && args.size) window.grid = args.size;
        },
      };
    }, {theme, size});
    await page.goto("http://127.0.0.1:" + server.httpServer.address().port);
    await page.waitForFunction(() => window.stream && document.querySelector(".xterm-rows"));
    for (const [width,height] of [[1280,800],[820,512]]) {
      await page.setViewportSize({width,height});
      await page.waitForTimeout(400);
      await page.evaluate(() => window.stream.onmessage(new TextEncoder().encode(
        "\r\n".repeat(100) + "demo$ ls\r\n\x1b[1;34m1panel\tSubLedger\r\n3x-ui\tcodex\x1b[0m\r\ndemo$ "
      ).buffer));
      await page.waitForTimeout(250);
      const result = await page.evaluate(() => {
        const el = s => document.querySelector(s);
        const rect = s => el(s).getBoundingClientRect();
        const rows = [...document.querySelectorAll(".xterm-rows > div")];
        const [cmd,first,second,last] = rows.slice(-4);
        function column(row, char) {
          const walker = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
          while (walker.nextNode()) {
            const i = walker.currentNode.textContent.indexOf(char);
            if (i < 0) continue;
            const range = document.createRange();
            range.setStart(walker.currentNode,i);
            range.setEnd(walker.currentNode,i+1);
            return range.getBoundingClientRect().left;
          }
          throw Error("missing ls column " + row.textContent);
        }
        const style = getComputedStyle(cmd.querySelector("span"));
        const delta = Math.abs(column(first,"S")-column(second,"c"));
        return {grid:window.grid, rows:rows.length, size:style.fontSize, family:style.fontFamily,
          delta, html:delta>1?[first.innerHTML,second.innerHTML]:undefined,
          bold:document.fonts.check('700 '+style.fontSize+' "JetBrains Mono"', "W"),
          loaded:document.fonts.check(style.fontSize+' "JetBrains Mono"', "W"),
          fg:style.color,bg:getComputedStyle(el(".shell")).backgroundColor,
          aligned:first.textContent.startsWith("1panel") && second.textContent.startsWith("3x-ui") &&
            delta <= 1,
          bottomGap:rect("footer").top-last.getBoundingClientRect().bottom,
          fits:rect(".xterm-screen").right<=rect(".terminal-grid").right+1 &&
            rect("footer").bottom<=innerHeight+1 && el("footer").scrollWidth<=el("footer").clientWidth+1 &&
            last.textContent.startsWith("demo$")};
      });
      console.log(theme, width, scale, JSON.stringify(result));
      assert.equal(result.grid[1],result.rows);
      assert.equal(result.size,size+"px");
      assert.match(result.family,/JetBrains Mono/);
      assert.equal(result.bg,"rgb(16, 18, 22)");
      assert.equal(result.fg,"rgb(217, 217, 217)");
      assert.ok(result.loaded && result.bold && result.fits && result.aligned && result.bottomGap>=10);
    }
    await page.close();
  }
} finally {
  await browser.close();
  await server.close();
}
