"""Draw the two panoramas in layers, from the sky to the nearest firs."""
from random import Random


def draw(night=False):
    rng = Random(86)
    sky, glow, haze, snow, sun, *ridges = (
        ("#0e1522", "#394568", "#9c6461", "#929bbe", "#ffe8c3", "#53597a", "#393f60", "#252f48", "#182537", "#0e1522")
        if night else
        ("#fcfbf7", "#fce6c7", "#ffb583", "#fff3da", "#ff9659", "#e7b292", "#c58269", "#886461", "#445452", "#203936"))
    out = [f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1600 820" preserveAspectRatio="none">
    <defs>
    <linearGradient id="sky" x2="0" y2="1"><stop stop-color="{sky}"/><stop offset=".32" stop-color="{glow}"/><stop offset=".63" stop-color="{haze}"/></linearGradient>
    <radialGradient id="light"><stop stop-color="{sky}"/><stop offset=".55" stop-color="{sky}" stop-opacity=".82"/><stop offset="1" stop-color="{sky}" stop-opacity="0"/></radialGradient>
    <linearGradient id="mist" x2="0" y2="1"><stop stop-color="{glow}" stop-opacity="0"/><stop offset="1" stop-color="{glow}" stop-opacity=".68"/></linearGradient>
    <path id="fir" d="M0 0l-3 10 1-1-3 7 2-1-4 8 4-2-6 10 8-2v5h2v-5l8 2-6-10 4 2-4-8 2 1-3-7 1 1z"/>
    </defs><path fill="url(#sky)" d="M0 0h1600v820H0z"/>
    <ellipse cx="800" cy="170" rx="858" ry="420" fill="url(#light)"/>
    <circle cx="1280" cy="323" r="59" fill="{sun}"/>''']
    for _ in range(24):
        x, y = rng.randrange(1600), rng.randrange(230, 460)
        w, h = rng.randrange(34,220), rng.randrange(1,5)
        if x < 225 or x > 1375:
            out.append(f'<ellipse cx="{x}" cy="{y}" rx="{w}" ry="{h}" fill="{snow}" opacity=".28"/>')
    layers = [
        [(0,325),(103,256),(178,344),(245,308),(355,404),(452,365),(660,502),(900,520),(1170,365),(1210,393),(1420,224),(1480,295),(1600,206)],
        [(0,259),(110,379),(178,360),(330,451),(400,424),(736,570),(1003,496),(1200,442),(1370,360),(1440,382),(1600,300)],
        [(0,368),(140,425),(210,420),(390,507),(821,620),(1120,532),(1320,448),(1420,451),(1600,359)],
        [(0,439),(175,524),(330,561),(735,700),(1170,591),(1390,536),(1510,460),(1600,432)],
        [(0,554),(168,625),(315,660),(790,790),(1250,701),(1460,617),(1600,523)]]
    def ridge(a, b, rough):
        x,y = a
        u,v = b
        if u-x < 7:
            return [a]
        mid = ((x+u)//2, round((y+v)/2 + rng.uniform(-1,1) * rough * (u-x)**.68))
        return ridge(a,mid,rough)+ridge(mid,b,rough)
    for i,points in enumerate(layers):
        line = []
        for a,b in zip(points,points[1:]):
            line.extend(ridge(a,b,[.85,.58,.43,.25,.21][i]))
        line.append(points[-1])
        path = 'M'+' '.join(f'{x},{y}' for x,y in line)+'V820H0Z'
        out.append(f'<path fill="{ridges[i]}" d="{path}"/>')
        if i == 0:
            for j,(x,y) in enumerate(line[:-1]):
                if y<348 and line[j+1][1]>y:
                    u,v=line[j+1]
                    out.append(f'<path fill="{snow}" opacity=".72" d="M{x} {y}L{u} {v}l{rng.randint(4,38)} {rng.randint(10,55)}Z"/>')
        if i>=2:
            out.append(f'<g fill="{ridges[i]}">')
            for x,y in line:
                if 320<x<1280: continue
                size = rng.uniform(.12,.85)*[0,0,.48,1,2.9][i]
                out.append(f'<use href="#fir" transform="translate({x} {round(y-27*size)}) scale({size:.2f})"/>')
            out.append('</g>')
        if i<4:
            out.append(f'<path fill="url(#mist)" d="{path}"/>')
    out.append('</svg>')
    return ''.join(out)
