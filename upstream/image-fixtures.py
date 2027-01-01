"""Extract Chromium's C++ parameter tables as data for cargo test. No browser build needed."""
import ast
import hashlib
import json
from pathlib import Path
import re
import sys

here = Path(__file__).resolve().parent
ref = Path(sys.argv[1])
checksums = {line[66:]: line[:64] for line in (here / 'SHA256SUMS').read_text().splitlines()}


def tables(path, declaration):
    name = 'third_party/blink/renderer/core/' + path + '_test.cc'
    raw = (ref / name).read_bytes()
    assert hashlib.sha256(raw).hexdigest() == checksums[name]
    body = re.sub(r'//.*', '', raw.decode())
    for block in body.split(declaration + '{')[1:]:
        values = []
        block = re.split(r'(?m)^ +}', block, maxsplit=1)[0]
        for row in re.findall(r'(?ms)^ +\{(.*?)\},[ \t]*$', block):
            row = row.replace('std::numeric_limits<float>::infinity()', '"Infinity"')
            row = re.sub(r'\b(true|false)\b', lambda m: m.group().title(), row)
            values.append(ast.literal_eval('(' + row + ')'))
        yield values


src, legacy = tables('html/parser/html_srcset_parser', 'std::vector<SrcsetParserTestCase>')
sizes, fractional = tables('css/parser/sizes_attribute_parser', 'SizesAttributeParserTestCase test_cases[] = ')
math, = tables('css/parser/sizes_math_function_parser', 'SizesCalcTestCase test_cases[] = ')
assert list(map(len, (src, legacy, sizes, fractional, math))) == [82, 2, 53, 53, 94]
for name, rows in [('srcset',src),('legacy',legacy),('sizes',sizes),('fractional',fractional),('math',math)]:
    file = here.parent / 'tests' / 'upstream' / (name+'.json')
    print(file.name, len(rows))
    file.write_text('[\n' + ',\n'.join('  '+json.dumps(row) for row in rows) + '\n]\n')
