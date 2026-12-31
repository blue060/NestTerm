// @vitest-environment jsdom
import { test,vi,expect } from "vitest";
import {createApp} from "vue";
import App from "../App.vue";
const invoke=vi.hoisted(()=>vi.fn());
vi.mock("@tauri-apps/api/core",()=>({invoke,Channel:class {}}));
vi.mock("../Files.vue",()=>({default:{template:"<div/>"}}));
vi.mock("../Shell.vue",()=>({default:{template:"<div/>"}}));
test("启动恢复队列自动传输，手动暂停项保持暂停",async()=>{
 localStorage.clear();
 invoke.mockImplementation(async(op)=>op==="storage_restore"?[[
 {id:"first",up:false,label:"FTPS · demo",paused:true},
 {id:"next",up:true,label:"S3 · demo",paused:false}
 ],1]:1)
 const root=document.createElement("div");
 document.body.append(root);
 const app=createApp(App);
 app.mount(root);
 try{
 await vi.waitFor(()=>expect(root.querySelector(".transfers")?.textContent).toContain("已暂停"))
 const runs=()=>invoke.mock.calls.filter(c=>c[0]==="storage_run").map(c=>c[1].id)
 expect(runs()).toEqual(["next"])
 Array.from(root.querySelectorAll(".transfers button")).find(b=>b.textContent?.includes("继续"))!.dispatchEvent(new MouseEvent("click"))
 await vi.waitFor(()=>expect(runs()).toEqual(["next","first"]))
 }finally{app.unmount();root.remove()}
})
