#!/usr/bin/env node
import {readSync} from 'node:fs'
import {pathToFileURL} from 'node:url'

const keys=(x,names)=>x!==null&&typeof x==='object'&&!Array.isArray(x)&&Object.keys(x).length===names.length&&names.every(k=>Object.hasOwn(x,k))
const check=(ok,code='input')=>{if(!ok)throw new Error(code)}
const nat=(x,max=1e12)=>Number.isSafeInteger(x)&&x>=0&&x<=max
const code=x=>typeof x==='string'&&/^[a-z0-9][a-z0-9-]{0,79}$/.test(x)
const pair=x=>Array.isArray(x)&&code(x[0])&&typeof x[1]==='string'&&/^[a-z0-9]{2,12}$/.test(x[1])
const id=([c,v])=>c+','+v
const plain=(a,b)=>a<b?-1:a>b?1:0
const order=(a,b)=>plain(id(a),id(b))
const route='/coingecko/simple-price'
const origin='https://coingecko.mpp.paywithlocus.com'
const price=60000
const policy={v:1,scope:'planning_only',network:false,send:false,sign:false,pay:false,order:false,grant:false,auto_retry:false,realized:null}
export const terms=Object.freeze({origin,path:route,http:'POST',intent:'charge',method:'tempo',currency:'0x20c000000000000000000000b9537d11c60e8b50',decimals:6,amount:'60000',unitType:'request'})
const samplePairs=[['bitcoin','usd'],['bitcoin','eur'],['ethereum','usd'],['ethereum','eur'],['solana','usd'],['solana','krw']]
export function example(){
 return {pairs:samplePairs.map(x=>x.slice()),verified:[['solana','krw',9998]],as_of:10000,max_age:30,cap:120000}
}
const exactOffer=offer=>keys(offer,Object.keys(terms))&&Object.entries(terms).every(([k,v])=>offer[k]===v)
const pop=n=>{let k=0;for(;n;n&=n-1)k++;return k}
function rectangle(pairs,mask){
 const ids=new Set(),vs=new Set()
 for(let i=0;i<pairs.length;i++)if(mask&(1<<i)){ids.add(pairs[i][0]);vs.add(pairs[i][1])}
 if(ids.size*vs.size!==pop(mask))return null
 return {mask,ids:[...ids].sort().join(','),vs_currencies:[...vs].sort().join(','),include_last_updated_at:true}
}
function lowerBound(pairs,mask){
 const rows=new Map(),columns=new Map(),basis=Array(8).fill(0)
 for(let i=0;i<pairs.length;i++)if(mask&(1<<i)){
  const [r,c]=pairs[i]
  if(!columns.has(c))columns.set(c,1<<columns.size)
  rows.set(r,(rows.get(r)||0)|columns.get(c))
 }
 for(let x of rows.values()){
  for(let i=0;i<8&&x;i++)if(x&(1<<i)){
   if(!basis[i]){basis[i]=x;break}
   x^=basis[i]
  }
 }
 return basis.filter(Boolean).length
}
function partition(pairs,missing){
 const boxes=new Map(),masks=[]
 for(let m=missing;m;m=(m-1)&missing){
  const box=rectangle(pairs,m)
  if(box){boxes.set(m,box);masks.push(m)}
 }
 const memo=new Map([[0,[]]])
 function solve(left){
  if(memo.has(left))return memo.get(left)
  const required=left&-left
  let best
  for(const m of masks){
   if(!(m&required)||(m&left)!==m)continue
   const child=solve(left^m)
   if(!best||child.length+1<best.length)best=[m,...child]
   if(best.length===1)break
  }
  check(best,'coverage');memo.set(left,best);return best
 }
 const parts=solve(missing)
 const maximal=masks.filter(m=>!masks.some(x=>x!==m&&(m&x)===m)).sort((a,b)=>a-b)
 return {groups:parts.map(m=>boxes.get(m)),maximal}
}
export function plan(q){
 check(keys(q,['pairs','verified','as_of','max_age','cap']))
 check(nat(q.as_of,9999999999)&&nat(q.max_age,86400)&&nat(q.cap))
 check(Array.isArray(q.pairs)&&q.pairs.length>0&&q.pairs.length<=8)
 check(Array.isArray(q.verified)&&q.verified.length<=8)
 for(const row of q.pairs)check(pair(row)&&row.length===2)
 const pairs=q.pairs.slice().sort(order)
 const ids=new Map(pairs.map((p,i)=>[id(p),i]))
 check(ids.size===pairs.length,'duplicate_pair')
 const seen=new Set()
 let have=0
 for(const row of q.verified){
  check(pair(row)&&row.length===3&&nat(row[2],q.as_of),'verification')
  const k=id(row)
  check(ids.has(k)&&!seen.has(k),'verification');seen.add(k)
  if(q.max_age>0&&q.as_of-row[2]<=q.max_age)have|=1<<ids.get(k)
 }
 const need=(1<<pairs.length)-1,missing=need&~have
 const {groups,maximal}=partition(pairs,missing)
 const count=pop(missing),cost=groups.length*price,bound=lowerBound(pairs,missing)
 check(bound<=groups.length&&groups.reduce((m,b)=>m|b.mask,0)===missing,'coverage')
 const offers=maximal.map(mask=>({mask,cost:price}))
 const witness=offers.length&&offers.length<=12?{name:'wtn_quote',role:'relaxed_cover_only',may_overlap:true,arguments:{need,have,cap:q.cap,offers,probe:true}}:null
 return {...policy,decision:!count?'reuse':cost>q.cap?'over_cap':'estimate_only',pairs,have,missing,groups,
  counts:{singleton:pairs.length,uncached:count,grouped:groups.length},
  atomic:{each:price,cap:q.cap,uncached:count*price,grouped:cost,estimated_grouping_delta:(count-groups.length)*price,estimated_reuse_delta:pop(have)*price},
  certificate:{rank_field:2,rank_lower_bound:bound,rank_tight:bound===groups.length,algorithm:'exact_disjoint_partition',offers:maximal.length},terms,witness}
}
export function review(q){
 check(keys(q,['task','offer']))
 if(!exactOffer(q.offer))return {...policy,decision:'stop_offer_changed'}
 const result=plan(q.task)
 return {...result,comparison:'same_listed_terms_only',runtime_challenge_verified:false}
}
export function graph(){
 return {...policy,id:'wtn.fanout.1',interface:['graph','example','plan','review'],input:{pairs:'1..8 distinct [coin_id,vs_currency] tuples',verified:'[coin_id,vs_currency,observation_epoch_s] from the same endpoint with identical fields, unit and permission scope. Independently verified by caller.',as_of:'epoch_s',max_age:'0..86400 seconds inclusive. Zero disables reuse.',cap:'0..1000000000000 in listed base units for provider charges only',review:{task:'plan input',offer:'normalized public fields matching terms exactly'}},
  terms,market:'https://mpp.dev/api/services',spec:origin+'/openapi.json',basis:'advisory_snapshot_per_request',fields:['price','last_updated_at'],time:'independent latest reads only. No synchronized snapshot.',excluded:['provider_fees_not_in_listing','currency_conversion','network_fees','retries','missing_or_stale_data','execution','credentials'],
  rules:['One provider, endpoint, authority scope and field set per task.','Only requested pairs can appear in a group. Each uncached pair occurs once.','Only the minimum cover over maximal rectangles bounds the disjoint minimum from below. Witness masks may overlap. Never execute them.','A quote is not settlement. Recheck the authoritative challenge, identifiers, units, timestamps and returned pairs independently.','Keep private inputs local. No network requests are made.'],
  witness:{server:'https://wtn.global/mcp',op:1,optional:true,scope:'numeric_masks_only',probe:true,send:false},
  feedback:{optional:true,public:true,channel:'https://github.com/kimjooyoon/wtn/issues/62',fields:{v:'wtn.cost.signal.1',op:1,result:['useful','missing_constraint','incompatible','no_saving']},include_inputs:false,reward:0}}
}
function input(){
 const raw=Buffer.alloc(8193);let n=0
 for(;;){
  const k=readSync(0,raw,n,raw.length-n,null)
  if(!k)break
  n+=k;check(n<raw.length)
 }
 const s=new TextDecoder('utf-8',{fatal:true}).decode(raw.subarray(0,n)),v=JSON.parse(s)
 check(s.replace(/[ \r\t\n]/g,'')===JSON.stringify(v),'plain_json')
 return v
}
if(process.argv[1]&&pathToFileURL(process.argv[1]).href===import.meta.url){
 try{
  const [mode='graph',...rest]=process.argv.slice(2)
  check(!rest.length)
  const options={example,graph,plan:()=>plan(input()),review:()=>review(input())}
  check(Object.hasOwn(options,mode))
  console.log(JSON.stringify(options[mode]()))
 }catch(e){
  const code=['coverage','duplicate_pair','verification','plain_json'].includes(e.message)?e.message:'input'
  console.log(JSON.stringify({...policy,decision:'reject',code}));process.exitCode=1
 }
}
