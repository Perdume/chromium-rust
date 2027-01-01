// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

var last = performance.now();var times = [];var id = setInterval(function() {  var current = performance.now();  var elapsed = current - last;  last = current;  times.push(elapsed);  if (times.length > 7) {    clearInterval(id);  }}, 1);
