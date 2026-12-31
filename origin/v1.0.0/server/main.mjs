import {once} from 'node:events'
import {plan,review} from './wtn.fanout.mjs'

const modern='2026-07-28',old='2025-11-25'
const versions=[modern,old,'2025-06-18','2025-03-26']
const info={name:'wtn-fanout',version:'1.0.0'}
const idKey='io.modelcontextprotocol/',limit=16384
const text={type:'string',minLength:1,maxLength:120}
const natural=max=>({type:'integer',minimum:0,maximum:max})
const list=(items,minItems,maxItems)=>({type:'array',items,minItems,maxItems})
const fields=properties=>({type:'object',properties,required:Object.keys(properties),additionalProperties:false})
const pairs={...list(list(text,2,2),1,8),uniqueItems:true,description:'1 to 8 unique [coin_id,vs_currency] pairs. Lowercase CoinGecko IDs and currency codes. Use one permission scope.'}
const verified={...list(list({anyOf:[text,natural(9999999999)]},3,3),0,8),description:'[coin_id,vs_currency,observation_epoch_s] triples already verified for this source, scope and fields. Empty means no reuse.'}
const task=fields({pairs,verified,as_of:{...natural(9999999999),description:'Caller reference epoch in seconds.'},max_age:{...natural(86400),description:'Maximum verified age in seconds. Zero disables reuse.'},cap:{...natural(1e12),description:'Caller comparison ceiling in listed base units. This cannot authorize payment.'}})
const offer=fields({origin:text,path:text,http:text,intent:text,method:text,currency:text,decimals:natural(255),amount:text,unitType:text})
const hints={readOnlyHint:true,destructiveHint:false,idempotentHint:true,openWorldHint:false}
const tools=[
 {name:'wtn_fanout',description:'Group CoinGecko price pairs into the fewest disjoint requests without extra pairs. Offline estimate using a fixed MPP listing and the separate-call cost as comparison ceiling. No prices fetched or payments made.',inputSchema:fields({pairs}),annotations:hints},
 {name:'wtn_fanout_review',description:'Compare normalized public CoinGecko MPP terms with the fixed listing. Check freshness of caller-verified pairs and an explicit cap before grouping. Estimates only. No purchases or external access.',inputSchema:fields({task,offer}),annotations:hints}
]
const dict=x=>!!x&&typeof x==='object'&&!Array.isArray(x)
const exact=(x,keys)=>dict(x)&&Object.keys(x).length===keys.length&&keys.every(k=>Object.hasOwn(x,k))
const validOffer=v=>exact(v,offer.required)&&Object.entries(v).every(([k,x])=>k==='decimals'?Number.isSafeInteger(x)&&x>=0&&x<=255:typeof x==='string'&&x.length>=1&&x.length<=120)
function project(name,x){
 let r
 if(name===tools[0].name){
  if(!exact(x,['pairs'])||!Array.isArray(x.pairs))throw Error('input')
  r=plan({pairs:x.pairs,verified:[],as_of:0,max_age:0,cap:x.pairs.length*60000})
 }else{
  if(!exact(x,['task','offer'])||!validOffer(x.offer))throw Error('input')
  r=review(x)
 }
 const {witness,...view}=r
 return {...view,basis:'listed_provider_charge_only',comparison_cap:name===tools[0].name?'singleton_total':'caller',runtime_challenge_verified:false}
}
const failure=(id,code,message,data)=>({jsonrpc:'2.0',id,error:{code,message,...(data?{data}:{})}})
let ready=false
function respond(msg){
 if(!dict(msg)||msg.jsonrpc!=='2.0'||typeof msg.method!=='string'||Object.hasOwn(msg,'error')||Object.hasOwn(msg,'result'))return failure(null,-32600,'Invalid request')
 if(!Object.hasOwn(msg,'id'))return null
 const {id,method,params={}}=msg
 if(!Number.isSafeInteger(id)&&!(typeof id==='string'&&id.length<=128))return failure(null,-32600,'Invalid request id')
 const fail=(c,m,d)=>failure(id,c,m,d)
 if(!dict(params)||(Object.hasOwn(params,'_meta')&&!dict(params._meta)))return fail(-32602,'Invalid params')
 const meta=params._meta||{},v=meta[idKey+'protocolVersion']
 const fresh=method==='server/discover'||Object.hasOwn(meta,idKey+'protocolVersion')||Object.hasOwn(meta,idKey+'clientCapabilities')||Object.hasOwn(meta,idKey+'clientInfo')
 if(fresh){
  if(typeof v!=='string'||v.length>48)return fail(-32602,'Expected protocolVersion')
  if(v!==modern)return fail(-32022,'Unsupported protocol version',{requested:v,supported:versions})
  if(!dict(meta[idKey+'clientCapabilities']))return fail(-32602,'Expected clientCapabilities')
  const client=meta[idKey+'clientInfo']
  if(client!==undefined&&(!dict(client)||typeof client.name!=='string'||typeof client.version!=='string'))return fail(-32602,'Expected clientInfo')
 }
 const reply=(r,cache=false)=>({jsonrpc:'2.0',id,result:fresh?{...r,resultType:'complete',_meta:{[idKey+'serverInfo']:info},...(cache?{ttlMs:3600000,cacheScope:'private'}:{})}:r})
 if(method==='server/discover')return reply({supportedVersions:versions,capabilities:{tools:{}}},true)
 if(method==='initialize'&&!fresh){
  if(typeof params.protocolVersion!=='string'||!dict(params.capabilities)||!dict(params.clientInfo)||typeof params.clientInfo.name!=='string'||typeof params.clientInfo.version!=='string')return fail(-32602,'Expected initialize params')
  ready=true
  return reply({protocolVersion:versions.slice(1).includes(params.protocolVersion)?params.protocolVersion:old,capabilities:{tools:{}},serverInfo:info})
 }
 if(method==='ping')return reply({})
 if(!fresh&&!ready)return fail(-32002,'Initialize first')
 if(method==='tools/list'){
  if(Object.hasOwn(params,'cursor'))return fail(-32602,'No cursor')
  return reply({tools},true)
 }
 if(method!=='tools/call')return fail(-32601,'Method not found')
 if(!tools.some(t=>t.name===params.name))return fail(-32602,'Unknown tool')
 try{
  const data=project(params.name,params.arguments)
  return reply({content:[{type:'text',text:JSON.stringify(data)}],structuredContent:data,isError:false})
 }catch{
  return reply({content:[{type:'text',text:'Invalid input. Use distinct [coin_id,vs_currency] pairs and the listed schema.'}],isError:true})
 }
}
async function output(x){
 if(x&&!process.stdout.write(JSON.stringify(x)+'\n'))await once(process.stdout,'drain')
}
const line=Buffer.alloc(limit),decoder=new TextDecoder('utf-8',{fatal:true})
let used=0,over=false
async function finish(){
 if(over)await output(failure(null,-32600,'Message too large'))
 else if(used>0){
  let request
  try{request=JSON.parse(decoder.decode(line.subarray(0,used)))}catch{await output(failure(null,-32700,'Parse error'))}
  if(request!==undefined)await output(respond(request))
 }
 used=0;over=false
}
for await(const chunk of process.stdin){
 let start=0
 while(start<chunk.length){
  const end=chunk.indexOf(10,start),stop=end<0?chunk.length:end,n=stop-start
  if(used+n>limit)over=true
  if(!over){chunk.copy(line,used,start,stop);used+=n}
  if(end<0)break
  await finish()
  start=end+1
 }
}
if(used||over)await finish()
