"""CN friendship inventory observations. One reply always describes one frame."""

import cv2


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
        region = gray[y0:y1, x0:x1]
        scores = cv2.matchTemplate(region, probe, cv2.TM_CCOEFF_NORMED)
        _, score, _, (u, v) = cv2.minMaxLoc(scores)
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

    close = find("close", left + 165, 59)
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
        enhance = find("enhance", right - 424, 679, dx=155, dy=260)
        if enhance:
            return dict(page="enhance", button=enhance, menu=menu)
        return dict(page="home", menu=menu)
    return dict(page="unknown")
