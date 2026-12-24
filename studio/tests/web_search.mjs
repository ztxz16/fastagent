// Standalone component regression, run with Node.js from the source tree.
import {readFileSync} from "node:fs"
import assert from "node:assert/strict"
import vm from "node:vm"
const src=readFileSync(new URL("../web/app.js",import.meta.url),"utf8")
const html=readFileSync(new URL("../web/index.html",import.meta.url),"utf8")
const controls=html.split('<div class="controls">')[1].split('</div>')[0]
assert.match(controls,/id="webSearch".*id="sandbox".*class="spacer".*id="model".*id="send"/s)
assert.ok(controls.includes('<span id="webLabel">自动联网</span>'))
const part=(from,to)=>{
  const i=src.indexOf(from),j=src.indexOf(to,i+1)
  assert.ok(i>=0&&j>i, from)
  return src.slice(i,j)
}
class Element {
  constructor(tag){this.tag=tag;this.children=[];this.value="";this.dataset={}}
  setAttribute(name,value){this[name]=value}
  append(...children){this.children.push(...children)}
  focus(){}
}
const input=new Element("textarea")
const actions=[]
let active=false
const thread={effort:'low',web_mode:'auto'}
const view={webSearch:new Element('button'),webLabel:new Element('span')}
let modal
const empty=()=>{}
const ctx=vm.createContext({
  s:{connection:{name:''}},configure:()=>actions.push(['configure']),
  input,document:{createElement:s=>new Element(s)}, URL, busy:()=>active,working:false,
  choices:[],home:false,connected:true,effort:'low',tr:()=>thread, $:id=>view[id],
  modal:()=>modal=new Element('div'),button:(icon,title,fn)=>({ ...new Element('button'),append:empty,setAttribute:empty,click:fn }),icon:empty,dismiss:empty,
  action:async(...a)=>{actions.push(a);if(a[0]==='web_mode')thread.web_mode=a[1].text},draftId:()=>"scope",drafts:new Map(),toast:empty,
  follow:true,controls:empty,closeDrawer:empty,hideChoices:empty,down:empty,stash:empty,
  chooseCommand:fn=>fn(),draftMode:'review',changeView:empty,render:empty,effort:'low'
})
vm.runInContext([
  part("function el(","const paths="),part("const webModes=","function stash("),
  part("function sourceLinks(","function tool("),part("async function submit(","function interrupt(")
].join("\n"),ctx)
ctx.webLabel()
input.value='保留尚未发送的任务'
await ctx.submit()
assert.equal(actions.pop()[0],'configure')
assert.equal(input.value,'保留尚未发送的任务')
ctx.s.connection.name='test-model'
assert.equal(view.webLabel.textContent,'自动联网')
assert.equal(view.webSearch['aria-label'],'联网模式 · 自动联网')
ctx.webSettings()
assert.equal(modal.children[0].children.length,3)
await modal.children[0].children[0].click()
assert.equal(thread.web_mode,'off')
ctx.webLabel()
assert.equal(view.webLabel.textContent,'不联网')
for(const text of ["本地任务","/web 单次查询","下一轮","/web auto","普通问题","/web force","新问题"]){
  input.value=text
  await ctx.submit()
}
const sends=actions.filter(([method])=>method==='send').map(x=>x[1])
assert.deepEqual(sends.map(p=>p.web_mode),['off','off','off','auto','force'])
assert.deepEqual(sends.map(p=>p.web_search),[undefined,'force',undefined,undefined,undefined])
assert.equal(sends[1].text,"单次查询")
const before=actions.length
active=true
input.value="/web 当前忙碌"
await ctx.submit()
assert.equal(actions.length,before)
active=false
ctx.home=true
await ctx.chooseWeb('off')
input.value='保密'
await ctx.submit()
assert.equal(actions.at(-1)[0],'begin')
assert.equal(actions.at(-1)[1].web_mode,'off')
ctx.home=false
vm.runInContext('webRetryAt=Date.now()+60000;webLabel()',ctx)
assert.equal(view.webLabel.textContent,'搜索暂停')
assert.match(view.webSearch.title,/每轮搜索 · 搜索暂停/)
vm.runInContext('webRetryAt=0;webLabel()',ctx)
assert.equal(view.webLabel.textContent,'每轮搜索')
const nodes=ctx.sourceLinks("Public snippets\n\n1. <img src=x>\nhttps://example.org/docs\n<img src=x>\n\n2. invalid\njavascript:alert(1)\nno\n\n3. invalid\nhttps://user:pw@example.org\nno").children
const anchors=nodes.filter(n=>n.tag==="a")
assert.equal(anchors.length,1)
assert.equal(anchors[0].textContent,"1. <img src=x>")
assert.equal(anchors[0].rel,"noreferrer noopener")
assert.equal(anchors[0].href,"https://example.org/docs")
assert.ok(!nodes.some(n=>n.tag==="img"))
console.log("Three search modes, per-turn override, offline display, busy handling and inert links OK")
