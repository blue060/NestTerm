import Cocoa
import WebKit

// Dispatch inside the isolated document. Native mouse motion on the user's
// desktop must not enter this test or be moved by the fixture.
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let config = WKWebViewConfiguration()
config.websiteDataStore = .nonPersistent()
let win = NSWindow(contentRect: NSRect(x:60,y:50,width:1080,height:690),
                   styleMask:[.titled,.resizable],backing:.buffered,defer:false)
let web = WKWebView(frame:win.contentView!.bounds,configuration:config)
win.contentView = web
web.load(URLRequest(url:URL(string:CommandLine.arguments[1])!))
func later(_ block:@escaping ()->Void){
    DispatchQueue.main.asyncAfter(deadline:.now()+0.3,execute:block)
}
func check(_ expected:Int, _ block:@escaping ()->Void){
    web.evaluateJavaScript("document.querySelector('aside').offsetWidth"){ value,error in
        print("sidebar",value ?? 0,"expected",expected)
        guard value as? Int == expected else {exit(1)}
        block()
    }
}
func evaluate(_ js:String,_ next:@escaping ()->Void){
    web.evaluateJavaScript(js){ _,error in
        if let error {print(error);exit(1)}
        later(next)
    }
}
func resetWidth(){
    evaluate("document.querySelector('.side-grip').dispatchEvent(new MouseEvent('dblclick'))"){
        check(238){print("PASS sidebar DOM drag, reload, clamp, restore and reset");exit(0)}
    }
}
func restoreWidth(){
    win.setContentSize(NSSize(width:1080,height:690))
    later{check(410,resetWidth)}
}
func clamp(){
    win.setContentSize(NSSize(width:840,height:620))
    later{check(360,restoreWidth)}
}
func reload(){
    web.reload()
    DispatchQueue.main.asyncAfter(deadline:.now()+1){check(410,clamp)}
}
let drag = """
(()=>{
 const grip=document.elementFromPoint(238,320)
 if(!grip.matches('.side-grip'))throw Error('grip obscured')
 // Synthetic pointer IDs have no OS capture. Route all three events to the grip.
 let captured=false
 grip.setPointerCapture=(id)=>{captured=id===17}
 for(const [type,x] of [['pointerdown',238],['pointermove',410],['pointerup',410]]){
   grip.dispatchEvent(new PointerEvent(type,{isPrimary:true,clientX:x,pointerId:17,button:0,bubbles:true}))
 }
 delete grip.setPointerCapture
 if(!captured||document.documentElement.classList.contains('sizing'))throw Error('drag state')
})()
"""
DispatchQueue.main.asyncAfter(deadline:.now()+1){
    check(238){evaluate(drag){check(410,reload)}}
}
DispatchQueue.main.asyncAfter(deadline:.now()+10){exit(2)}
app.run()
