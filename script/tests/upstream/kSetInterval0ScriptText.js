// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

var last = performance.now();var elapsed;var interval;function setIntervalCallback() {  var current = performance.now();  elapsed = current - last;  clearInterval(interval);}interval = setInterval(setIntervalCallback, 0);
