local j = require("compute").json
local value = j.decode([=[{"name":"caf\u00e9\ud83c\udf31","a":[1,null,3],"b":null,"c":[],"d":{}}]=])
return j.decode(j.encode(value))
