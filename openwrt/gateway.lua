-- No networking on snapshot requests. Only administrator-supplied paths.
local json = require("luci.jsonc")
local M = {}
local path = "/etc/pulse-monitor.json"
local cache = "/var/run/pulse-monitor/sites.json"
local function document(file, limit)
  local f = io.open(file, "r")
  if not f then return nil end
  local s = f:read(limit+1)
  f:close()
  if not s or #s > limit then return false end
  local ok, obj = pcall(json.parse, s)
  if ok and type(obj) == "table" and s:match("^%s*{") then return obj end
  return false
end

function M.config()
  local obj = document(path, 65536)
  if not obj or obj.version ~= 2 then return nil end
  return obj
end

local function port(p)
  return type(p) == "number" and p >= 1 and p <= 65535 and p%1 == 0
end
local function targets(cfg)
  if cfg.tcp_enabled ~= true then return nil end
  local allowed = cfg.targets
  if type(cfg.targets_file)=="string" and cfg.targets_file:sub(1,1)=="/" then
    local source = document(cfg.targets_file,65536)
    if source and source.generated~=nil then
      local now=os.time()
      if type(source.generated)~="number" or source.generated>now or now-source.generated>600 then return nil end
    end
    allowed = source and source.targets
  end
  if type(allowed)~="table" then return nil end
  local t,n={},0
  for name,pair in pairs(allowed) do
    if type(name)=="string" and #name>0 and #name<=256 and not name:find("%c")
       and type(pair)=="table" and require("checks").public(pair[1]) and port(pair[2]) then
      n=n+1
      if n>64 then return nil end
      t[name]={pair[1],pair[2]}
    end
  end
  if n>0 then return t end
end
local function has_sites(cfg)
  return type(cfg.sites)=="table" and #cfg.sites>0
end
local function can_compare(cfg)
  return has_sites(cfg) and port(cfg.site_proxy_port) and
    type(cfg.direct_interface)=="string" and  #cfg.direct_interface<=15 and cfg.direct_interface:match("^[a-zA-Z0-9_][a-zA-Z0-9_.%-]*$")~=nil
end
local function recent(now)
  local data=document(cache,65536)
  if data and type(data.checked)=="number" and data.checked<=now and now-data.checked<=150 then
    if now-data.checked>75 or (data.internet~="up" and data.internet~="down") then
      data.internet="unknown"
    end
    return data
  end
  return {internet="unknown"}
end
function M.query(cfg,q,now)
  if q=="internet" then
    if not has_sites(cfg) then return {internet="unknown"} end
    local cached=recent(now)
    return {internet=cached.internet,checked=cached.checked}
  elseif q=="targets" then
    return {targets=targets(cfg) or {}}
  end
  local domain=q:match("^site=([a-zA-Z0-9%.%-]+)$")
  if domain and #domain<=253 and can_compare(cfg) then
    local ok,coord=pcall(require,"coord")
    if not ok then return {error="coord"} end
    return coord.site(cfg,domain:lower())
  end
end

function M.extend(cfg,v,now)
  local data=require("telemetry").collect(cfg,now)
  for _,k in ipairs({"subscription","backup","pc_backup","failopen","events","stability"}) do
    v[k]=data[k]
  end
  local wan=false
  if has_sites(cfg) then
    local cached=recent(now)
    v.sites,v.checked,v.internet=cached.sites,cached.checked,cached.internet
    wan=v.internet=="up" or v.internet=="down"
  end
  v.version,v.basic=2,false
  v.capabilities={tcp=targets(cfg)~=nil,site=can_compare(cfg),failopen=v.failopen~=nil,
    internet=wan,stability=v.stability~=nil}
end

-- Called only from the local scheduler, never from CGI.
local function commit(result)
  local body=json.stringify(result)
  if not body or #body>65536 then return false end
  local tmp=cache..".next"
  local f=io.open(tmp,"w")
  if not f then return false end
  local wrote=f:write(body)
  local closed=f:close()
  if wrote and closed and os.rename(tmp,cache) then return true end
  os.remove(tmp)
  return false
end
function M.refresh(cfg)
  if not has_sites(cfg) then return false end
  local result=require("coord").batch(cfg,commit)
  return result and not result.error
end
return M
