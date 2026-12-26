// Run with Node from the source tree. Browser markup is text, never interpreted HTML.
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'
import vm from 'node:vm'
import {Blob, atob} from 'node:buffer'
const src=readFileSync(new URL('../web/app.js',import.meta.url),'utf8')
const dom=readFileSync(new URL('../src/browser/dom.js',import.meta.url),'utf8')
assert.equal(typeof vm.runInNewContext('('+dom+')'),'function')
const section=(a,b)=>{const i=src.indexOf(a),j=src.indexOf(b,i+1);assert(i>=0&&j>i);return src.slice(i,j)}
class Element{
  constructor(tag,cls,text){Object.assign(this,{tag,cls,text,children:[],value:''})}
  setAttribute(){}
  append(...els){this.children.push(...els)}
  focus(){}
  click(){clicked=this}
}
let modal,clicked,mode='review',payload,blob
const input=new Element('textarea'),noop=()=>{}
const ctx=vm.createContext({input,mode,busy:()=>false,working:false,connected:true,toast:noop,hideChoices:noop,
  modal:()=>modal=new Element('div'),draftId:()=>1,permission:()=>mode,controls:noop,stash:noop,dismiss:noop,
  el:(...args)=>new Element(...args),button:(icon,label,fn)=>({icon,label,fn,append:noop}),Blob,atob,
  URL:class extends URL{static createObjectURL(b){blob=b;return 'blob:verified'}},setTimeout:noop,
  call:async(m,p)=>{assert.equal(m,'download');payload=p;return {name:'sample.csv',data:'YWJj'}}})
vm.runInContext(section("const browserActions=","const toolNames="),ctx)
ctx.browserDialog()
let [,address,,task,,actions]=modal.children[0].children
actions.children[0].fn()
assert.equal(address.value,'demo')
assert.match(task.value,/CSV/)
actions.children[2].fn()
assert(input.value.startsWith('/browser demo '))
address.value='file:///test';input.value='do not replace'
actions.children[2].fn()
assert.equal(input.value,'do not replace')
address.value='https://example.com/'
actions.children[2].fn()
assert(input.value.startsWith('/browser https://example.com/ '))
mode='read';ctx.browserDialog()
const items=modal.children[0].children
items[5].children[0].fn()
assert(!items[3].value.includes('CSV'))
const file=ctx.browserFile({run:'turn-1',leaf:'file-1-sample.csv',name:'sample.csv',size:3})
ctx.tr=()=>({id:'thread-1'})
await file.fn()
assert.equal(payload.source,'turn-1')
assert.equal(payload.leaf,'file-1-sample.csv')
assert.equal(clicked.download,'sample.csv')
assert.equal(clicked.href,'blob:verified')
assert.equal(await blob.text(),'abc')
assert(src.includes("['browser','操作网页',browserDialog]"))
let dialog,copied
ctx.document={body:{append:d=>{dialog=d}}}
ctx.tr=()=>({id:'thread-1'})
ctx.copy=id=>{copied=id}
Element.prototype.showModal=function(){this.open=true}
const card=ctx.browserFile({mime:'image/png',width:1024,height:1024,seed:3,
  image_id:'image_demo',name:'example.png',run:'turn-2',leaf:'file-image_demo.png'})
assert.equal(card.children.length,3)
await card.children[0].fn()
assert.equal(dialog.open,true)
assert.equal(dialog.children[0].src,'data:image/png;base64,YWJj')
assert.equal(payload.source,'turn-2')
await card.children[2].fn()
assert.equal(copied,'image_demo')
let revoked
ctx.URL.revokeObjectURL=value=>{revoked=value}
const movie=ctx.browserFile({mime:'video/mp4',width:832,height:480,frames:124,fps:24,seed:42,size:3,
  video_id:'video_demo',name:'demo.mp4',run:'turn-3',leaf:'file-video_demo.mp4'})
await movie.children[0].fn()
const player=dialog.children[0]
assert(player.controls && player.playsInline)
assert.equal(player.src,'blob:verified')
assert.equal(blob.type,'video/mp4')
player.pause=()=>{}
dialog.remove=()=>{}
dialog.onclose()
assert.equal(revoked,'blob:verified')
await movie.children[2].fn()
assert.equal(copied,'video_demo')
console.log('Video playback, cleanup and ID copy passed')
console.log("Browser dialog, URL guards, image preview, ID copy and direct file saving passed")
