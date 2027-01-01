// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

var last = performance.now();var elapsed;function setTimeoutCallback() {  var current = performance.now();  elapsed = current - last;}setTimeout(setTimeoutCallback, 0);
