export const moduleOk = true;
export const describe = (results) =>
  Object.entries(results).map(([k, v]) => `${v.pass ? "PASS" : "FAIL"}  ${k}: ${v.detail}`).join("\n");
