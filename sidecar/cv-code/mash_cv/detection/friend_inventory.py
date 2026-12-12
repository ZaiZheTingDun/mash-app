"""CN friendship inventory observations. One reply always describes one frame."""

import cv2
import numpy as np


def read_inventory(img, template):
    h, w = img.shape[:2]
    scale = h / 1080
    width = w / scale
    mid = width / 2
    # FGO centers dialogs but pins HUD controls to a maximum 2160-wide area.
    left = max(0, mid - 1080)
    right = width - left
    gray = cv2.cvtColor(img, cv2.COLOR_BGR2GRAY)

    def rect(x, y, dx, dy):
        return (max(0, round((x - dx) * scale)), max(0, round((y - dy) * scale)),
                min(w, round((x + dx) * scale)), min(h, round((y + dy) * scale)))

    def find(name, x, y, dx=24, dy=20, threshold=.86):
        source = template("summon_friends_point/inventory_" + name)
        th, tw = source.shape
        x0, y0, x1, y1 = rect(x, y, tw / 2 + dx, th / 2 + dy)
        tw, th = round(tw * scale), round(th * scale)
        if x1 - x0 < tw or y1 - y0 < th:
            return None
        probe = cv2.resize(source, (tw, th), interpolation=cv2.INTER_AREA)
        source_frame = img[:, :, 2] if name == "gold" else gray
        region = source_frame[y0:y1, x0:x1]
        scores = cv2.matchTemplate(region, probe, cv2.TM_CCOEFF_NORMED)
        _, score, _, (u, v) = cv2.minMaxLoc(scores)
        if name == "zero" and score >= threshold:
            # The fixed /999 suffix can hide a different leading digit (notably 6).
            # Verify the digit alone at the alignment of the whole counter.
            digit_w = round(35 * scale)
            digit = region[v:v + th, u:u + digit_w]
            if cv2.matchTemplate(digit, probe[:, :digit_w], cv2.TM_CCOEFF_NORMED)[0, 0] < .90:
                return None
        if name == "previous" and score < threshold:
            # The white chevrons overlay changing artwork and banner text.
            # Match their bright cores without relying on a dark background.
            bright = cv2.threshold(region, 225, 255, cv2.THRESH_BINARY)[1]
            shape = cv2.threshold(probe, 225, 255, cv2.THRESH_BINARY)[1]
            scores = cv2.matchTemplate(bright, shape, cv2.TM_CCOEFF_NORMED)
            _, score, _, (u, v) = cv2.minMaxLoc(scores)
            threshold = .82
        if score >= threshold:
            return dict(x=(x0 + u + tw / 2) / w, y=(y0 + v + th / 2) / h)
        return None

    def color(x, y):
        x0, y0, x1, y1 = rect(x, y, 10, 10)
        return img[y0:y1, x0:x1].mean(axis=(0, 1))

    def toggles(centers):
        states = []
        for x, y in centers:
            b, g, r = color(x - 94, y)
            if min(b, g, r) > 172 and max(b, g, r) - min(b, g, r) < 38:
                states.append(True)
            elif b > 138 and b - r > 65:
                states.append(False)
            else:
                return None
        return states

    if find("confirm", mid, 72) and find("return", mid + 300, 936) and find("cancel", mid - 300, 936):
        x0, y0, x1, y1 = rect(mid, 798, 586, 65)
        b, g, r = cv2.split(img[y0:y1, x0:x1].astype(np.int16))
        red = (r > 115) & (r - g > 55) & (r - b > 40)
        gold = find("gold", mid, 802, dy=40, threshold=.78)
        if gold:
            cx, cy = round(gold["x"] * w) - x0, round(gold["y"] * h) - y0
            red[max(0, cy-round(22*scale)):cy+round(22*scale),
                cx-round(156*scale):cx+round(156*scale)] = False
        return dict(page="confirm", gold=bool(gold), warning=bool(red.sum() > 30 * scale**2))

    if find("settings", mid, 98):
        result = dict(page="filter")
        x0, y0, x1, y1 = rect(mid + 743, 506, 8, 350)
        rows = np.flatnonzero(gray[y0:y1, x0:x1].mean(axis=1) > 188)
        if rows.size:
            result["thumb"] = float((rows.mean() + y0) / h)
        if find("rarity", mid, 268, dy=6):
            result["stars"] = toggles([(mid + 281 * i, 367) for i in (2, 1, 0, -1, -2)])
            result["classes"] = toggles([(mid + 281 * i, y) for y in (600, 718, 840)
                                         for i in (-2, -1, 0, 1, 2)])
        kind = find("kind", mid, 464, dy=280)
        if kind:
            y = kind["y"] * 1080 + 100
            if 190 < y < 825:
                result.update(kindY=y / 1080, kinds=toggles([(mid+i, y) for i in (-318, 0, 318)]))
        return result

    close = find("close", left + 165, 59)
    if close and (find("sell", right - 200, 50) or find("sell_16x9", right - 192, 50)):
        # Require a lit servant tab, selection mode, and a readable filter button.
        button = find("filter", right - 455, 195, dx=75, threshold=.75)
        if not button or not find("tab", left + 158, 173) or not find("select", left + 64, 398):
            return dict(page="otherTab", close=close)
        b, _, r = color(button["x"] * width - 54, 190)
        if color(left+60, 173)[2] < 185 or color(left+70, 375)[2] < 185:
            return dict(page="otherTab", close=close)
        # Decide is centered at y=978 on the wide layout and y=1002 at 16:9.
        ready = find("decide", right - 195, 990, dx=60, dy=32)
        if not ready:
            return dict(page="unknown")
        brightness = color(ready["x"] * width - 105, ready["y"] * 1080).mean()
        # The counter is centered. In 10/999 or 20/999 the matching suffix
        # moves right by half a digit, so only accept 0/999 at the center.
        zero = find("zero", button["x"] * width - 182, 195, dx=5, threshold=.94)
        return dict(page="sale", close=close, button=button, decide=ready,
                    filtered=bool(r > 170 and b < 80),
                    clear=bool(zero and brightness < 140),
                    selected=bool(not zero and brightness > 175),
                    empty=bool(find("empty", mid - 175, 655, dx=145)))

    if close and find("ce", right - 400, 51):
        return dict(page="ce", close=close)
    # Full-inventory navigation can leave a two-line 返回强化菜单 instead of 关闭.
    back = find("back_enhance", left + 162, 64)
    if back and find("ce", right - 400, 51, threshold=.80):
        return dict(page="ce", close=back)
    if find("nav", mid - 496, 942, dx=100):
        return dict(page="navigation")
    # After a display resize the menu can stay pinned to the physical edge.
    menu = find("menu", right - 152, 974, dx=155)
    if find("summon", right - 188, 50, threshold=.56):
        notice = find("notice", mid, 842)
        if notice:
            return dict(page="notice", button=notice)
        previous = find("previous", left + 68, 540, dx=85, dy=45, threshold=.72)
        return dict(page="pool", menu=menu, button=previous,
                    free=bool(find("free", mid, 769)))
    if menu:
        shop = find("shop", right - 416, 520, dx=155, dy=300)
        enhance = find("enhance", right - 424, 679, dx=155, dy=260)
        if shop:
            return dict(page="shop", button=shop, menu=menu)
        if enhance:
            return dict(page="enhance", button=enhance, menu=menu)
        return dict(page="home", menu=menu)
    return dict(page="unknown")
