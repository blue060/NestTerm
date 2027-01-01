// @vitest-environment jsdom
import { test,vi,expect } from "vitest";
import {createApp,nextTick} from "vue";
import App from "../App.vue";
const invoke=vi.hoisted(()=>vi.fn());
vi.mock("@tauri-apps/api/core",()=>({invoke,Channel:class {}}));
vi.mock("../Files.vue",()=>({default:{template:"<div/>"}}));
vi.mock("../Shell.vue",()=>({default:{template:"<div/>"}}));
test("恢复传输队列后仍可手动恢复工作区，切换首页保留分屏",async()=>{
 localStorage.clear();
 localStorage.plusLocal="true";
 const hosts=["one","two"].map(id=>({id,name:id,host:id,user:"fixture",port:22,stored:true}));
 localStorage.hosts=JSON.stringify(hosts);
 const views=hosts.map(({id,host,user,port})=>{
   localStorage.setItem(JSON.stringify([host,port]),"pin");
   return {owner:JSON.stringify({id,host,port,user,keyPath:"",pin:"pin"}),files:false,stored:true,auto:true};
 });
 localStorage.workspace=JSON.stringify({views,active:0,layout:{a:"0",b:"1",rows:false,ratio:42}});
 invoke.mockReset().mockImplementation(async op=>op==="storage_restore"?[[{id:"job",up:true,label:"paused",paused:true}],0]:undefined);
 const root=document.createElement("div");
 document.body.append(root);
 const app=createApp(App);
 app.mount(root);
 const click=async(selector:string)=>{root.querySelector<HTMLButtonElement>(selector)!.click();await nextTick()};
 try{
   await vi.waitFor(()=>expect(root.querySelector(".transfers")).toBeTruthy());
   await click(".home-tab");
   await click('[title="恢复上次工作区"]');
   await vi.waitFor(()=>expect(root.querySelectorAll(".session-tab")).toHaveLength(3));
   expect(root.querySelector(".divider")?.getAttribute("title")).toContain("42%");
   await click('.tab-strip [title="本地终端"]');
   expect(root.querySelector(".divider")).toBeNull();
   await click(".session-tab:nth-of-type(3)");
   expect(root.querySelector(".divider")?.getAttribute("title")).toContain("42%");
   await click(".home-tab");
   await click(".session-tab:nth-of-type(3)");
   expect(root.querySelector(".divider")?.getAttribute("title")).toContain("42%");
   expect(invoke.mock.calls.filter(([op])=>op==="authenticate")).toHaveLength(2);
 }finally{app.unmount();root.remove()}
});

test("工作区丢失原活动主机和部分布局时仍能恢复剩余分屏",async()=>{
 localStorage.clear();
 const hosts=["one","two"].map(id=>({id,name:id,host:id,user:"fixture",port:22,stored:true}));
 localStorage.hosts=JSON.stringify(hosts);
 const views=hosts.map(({id,host,user,port})=>({
   owner:JSON.stringify({id,host,port,user,keyPath:"",pin:""}), files:false,stored:false,auto:false
 }));
 localStorage.workspace=JSON.stringify({views:[null,...views],active:0,
   layout:{a:null,b:{a:"1",b:"2",rows:true,ratio:110}}});
 localStorage.autoRestore="true";
 invoke.mockReset().mockResolvedValue([[],0]);
 const root=document.createElement("div");
 document.body.append(root);
 const app=createApp(App);
 app.mount(root);
 try{
   await nextTick();
   expect(root.querySelectorAll(".locked")).toHaveLength(2);
   expect(root.querySelector(".divider")?.getAttribute("title")).toContain("90%");
   expect(root.querySelector(".workspace.vertical")).toBeTruthy();
   expect(invoke.mock.calls.some(([op])=>op==="authenticate")).toBe(false);
 }finally{app.unmount();root.remove()}
});

test("取消请求失败时保留队列项并允许重试",async()=>{
 localStorage.clear();
 let fail=true;
 invoke.mockReset().mockImplementation(async op=>{
   if(op==="storage_restore")return [[{id:"job",up:true,label:"fixture",paused:true}],0];
   if(op==="storage_stop"&&fail)throw Error("fixture failure");
 });
 const root=document.createElement("div");
 document.body.append(root);
 const app=createApp(App);
 app.mount(root);
 const cancel=()=>Array.from(root.querySelectorAll(".transfers button")).find(b=>b.textContent?.trim()==="取消")!.dispatchEvent(new MouseEvent("click"));
 try {
   await vi.waitFor(()=>expect(root.textContent).toContain("fixture"));
   root.querySelector(".session-tab .close")!.dispatchEvent(new MouseEvent("click"));
   await nextTick();
   expect(root.textContent).toContain("关闭标签将取消未完成的传输");
   root.querySelector<HTMLButtonElement>(".veil .host-end button")!.click();
   await nextTick();
   expect(invoke.mock.calls.some(([op])=>op==="storage_stop")).toBe(false);
   cancel();
   await vi.waitFor(()=>expect(root.textContent).toContain("取消失败"));
   expect(root.querySelector(".transfers")?.textContent).toContain("已暂停");
   fail=false;
   cancel();
   await vi.waitFor(()=>expect(root.querySelector(".transfers")).toBeNull());
 } finally {app.unmount();root.remove()}
});

test("启动恢复队列自动传输，手动暂停项保持暂停",async()=>{
 localStorage.clear();
 invoke.mockReset().mockImplementation(async(op)=>op==="storage_restore"?[[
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
