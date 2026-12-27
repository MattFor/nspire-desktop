// The snippets of the Python menus, from crates/nspire-desktop/src/model/pymenu.rs. ‹…› is an empty field, \r a line
// break; the caret goes past the last one only when it is \r\n. What needs a handheld or its keys is left out.
export const SNIPPETS = [
    [
        'Built-ins',
        [
            [
                'Functions',
                [
                    ['def function():', 'def ‹function›(‹argument›):\r  ‹block›'],
                    ['return', 'return \r']
                ]
            ],
            [
                'Control',
                [
                    ['if..', 'if ‹BooleanExpr›:\r'],
                    ['if..else..', 'if ‹BooleanExpr›:\r  ‹block›\relse:\r  ‹block›'],
                    [
                        'if..elif..else..',
                        'if ‹BooleanExpr›:\r  ‹block›\relif ‹BooleanExpr›:\r  ‹block›\relse:\r  ‹block›'
                    ],
                    ['for index in range(size):', 'for ‹index› in range(‹size›):\r  ‹block›'],
                    ['for index in range(start, stop):', 'for ‹index› in range(‹start›,‹stop›):\r  ‹block›'],
                    [
                        'for index in range(start, stop, step):',
                        'for ‹index› in range(‹start›,‹stop›,‹step›):\r  ‹block›'
                    ],
                    ['for index in list:', 'for ‹index› in ‹list›:\r  ‹block›'],
                    ['while..', 'while ‹BooleanExpr›:\r  ‹block›'],
                    ['elif:', 'elif ‹BooleanExpr›:\r  ‹block›'],
                    ['else:', 'else:\r  ‹block›']
                ]
            ],
            [
                'Ops',
                [
                    ['x=y', '='],
                    ['x==y', '=='],
                    ['x!=y', '!='],
                    ['x>y', '>'],
                    ['x>=y', '>='],
                    ['x<y', '<'],
                    ['x<=y', '<='],
                    [' and ', ' and '],
                    [' or ', ' or '],
                    ['not ', 'not '],
                    ['True', 'True'],
                    ['False', 'False']
                ]
            ],
            [
                'Lists',
                [
                    ['[]', '[]'],
                    ['list()', 'list(‹sequence›)'],
                    ['len()', 'len(‹list›)'],
                    ['max()', 'max(‹list›)'],
                    ['min()', 'min(‹list›)'],
                    ['.append()', '.append(‹item›)'],
                    ['.remove()', '.remove(‹item›)'],
                    ['range(start, stop, step)', 'range(‹start›,‹stop›,‹step›)'],
                    ['for index in range(start, stop, step)', 'for ‹index› in range(‹start›,‹stop›,‹step›)'],
                    ['.insert()', '.insert(‹index›,‹item›)'],
                    ['.split()', '.split(‹delimiter›)'],
                    ['sum()', 'sum(‹list›)'],
                    ['sorted()', 'sorted(‹list›)'],
                    ['.sort()', '.sort()']
                ]
            ],
            [
                'Type',
                [
                    ['int()', 'int( )'],
                    ['float()', 'float( )'],
                    ['round(x, ndigits)', 'round( )'],
                    ['str()', 'str( )'],
                    ['complex()', 'complex( )'],
                    ['type()', 'type( )']
                ]
            ],
            [
                'I/O',
                [
                    ['print()', 'print( )\r'],
                    ['input()', 'input( )'],
                    ['eval()', 'eval( )'],
                    ['.format()', '.format(‹item›)']
                ]
            ]
        ]
    ],
    [
        'Math',
        [
            ['from math import *', 'from math import *\r\n'],
            '-',
            [
                'Const',
                [
                    ['e', 'e'],
                    ['pi', 'pi']
                ]
            ],
            [
                'Trig',
                [
                    ['radians()', 'radians( )'],
                    ['degrees()', 'degrees( )'],
                    ['sin()', 'sin( )'],
                    ['cos()', 'cos( )'],
                    ['tan()', 'tan( )'],
                    ['asin()', 'asin( )'],
                    ['acos()', 'acos( )'],
                    ['atan()', 'atan( )'],
                    ['atan2(y, x)', 'atan2(‹y-value›,‹x-value›)']
                ]
            ],
            ['fabs()', 'fabs( )'],
            ['sqrt()', 'sqrt( )'],
            ['exp()', 'exp( )'],
            ['pow(x, y)', 'pow(‹x-value›,‹y-value›)'],
            ['log(x, base)', 'log(‹value›,‹base›)'],
            ['fmod(x, y)', 'fmod(‹x-value›,‹y-value›)'],
            ['ceil()', 'ceil( )'],
            ['floor()', 'floor( )'],
            ['trunc()', 'trunc( )'],
            ['frexp()', 'frexp( )']
        ]
    ],
    [
        'Random',
        [
            ['from random import *', 'from random import *\r\n'],
            '-',
            ['random()', 'random()'],
            ['uniform(min, max)', 'uniform(‹min›,‹max›)'],
            ['randint(min, max)', 'randint(‹min›,‹max›)'],
            ['choice(sequence)', 'choice(‹sequence›)'],
            ['randrange(start, stop, step)', 'randrange(‹start›,‹stop›,‹step›)'],
            ['seed()', 'seed(‹integer›)']
        ]
    ],
    [
        'TI PlotLib',
        [
            ['import ti_plotlib as plt', 'import ti_plotlib as plt\r\n'],
            '-',
            [
                'Setup',
                [
                    ['cls()', 'plt.cls()\r'],
                    ['window(xmin, xmax, ymin, ymax)', 'plt.window(‹xmin›,‹xmax›,‹ymin›,‹ymax›)\r'],
                    ['auto_window(x-list, y-list)', 'plt.auto_window(‹x-list›,‹y-list›)\r'],
                    ['grid(x-scale, y-scale, "style")', 'plt.grid(‹xScale›,‹yScale›,"‹style›")\r'],
                    ['axes("mode")', 'plt.axes("‹mode›")\r'],
                    [
                        'labels("x-label", "y-label", x-row, y-row)',
                        'plt.labels("‹x-label›","‹y-label›",‹x-row›,‹y-row›)\r'
                    ],
                    ['title("title")', 'plt.title("‹title›")\r'],
                    ['show_plot()', 'plt.show_plot()\r'],
                    ['use_buffer()', 'plt.use_buffer()\r']
                ]
            ],
            [
                'Draw',
                [
                    ['color(red, green, blue)', 'plt.color(‹red›,‹green›,‹blue›)\r'],
                    ['cls()', 'plt.cls()\r'],
                    ['show_plot()', 'plt.show_plot()\r'],
                    ['scatter(x-list, y-list, "mark")', 'plt.scatter(‹x-list›,‹y-list›,"‹mark›")\r'],
                    ['plot(x-list, y-list, "mark")', 'plt.plot(‹x-list›,‹y-list›,"‹mark›")\r'],
                    ['plot(x, y, "mark")', 'plt.plot(‹x›,‹y›,"‹mark›")\r'],
                    ['line(x1, y1, x2, y2, "mode")', 'plt.line(‹x1›,‹y1›,‹x2›,‹y2›,"‹mode›")\r'],
                    ['lin_reg(x-list, y-list, "display")', 'plt.lin_reg(‹x-list›,‹y-list›,"‹display›")\r'],
                    ['pen("size", "style")', 'plt.pen("‹size›","‹style›")\r'],
                    ['text_at(row, "text", "align")', 'plt.text_at(‹row›,"‹text›","‹align›")\r']
                ]
            ],
            [
                'Properties',
                [
                    ['xmin', 'plt.xmin'],
                    ['xmax', 'plt.xmax'],
                    ['ymin', 'plt.ymin'],
                    ['ymax', 'plt.ymax'],
                    ['m', 'plt.m'],
                    ['b', 'plt.b']
                ]
            ]
        ]
    ],
    [
        'More Modules',
        [
            [
                'Complex Math',
                [
                    ['from cmath import *', 'from cmath import *\r\n'],
                    '-',
                    ['complex(real, imag)', 'complex(‹real›,‹imag›)'],
                    ['rect(modulus, argument)', 'rect(‹modulus›,‹argument›)'],
                    ['.real', '.real'],
                    ['.imag', '.imag'],
                    ['polar()', 'polar( )'],
                    ['phase()', 'phase( )'],
                    ['exp()', 'exp( )'],
                    ['cos()', 'cos ()'],
                    ['sin()', 'sin( )'],
                    ['log()', 'log( )'],
                    ['log10()', 'log10( )'],
                    ['sqrt()', 'sqrt( )']
                ]
            ],
            [
                'Time',
                [
                    ['from time import *', 'from time import *\r\n'],
                    '-',
                    ['sleep(seconds)', 'sleep(‹seconds›)\r'],
                    ['clock()', 'clock()'],
                    ['localtime()', 'localtime()'],
                    ['ticks_cpu()', 'ticks_cpu()'],
                    ['ticks_diff()', 'ticks_diff(‹tick1›,‹tick2›)']
                ]
            ],
            [
                'TI System',
                [
                    ['from ti_system import *', 'from ti_system import *\r\n'],
                    '-',
                    ['recall_value("name")', '‹var›=recall_value("‹name›")\r'],
                    ['store_value("name", value)', 'store_value("‹name›",‹value›)\r'],
                    ['recall_list("name")', '‹list›=recall_list("‹name›")\r'],
                    ['store_list("name", list)', 'store_list("‹name›",‹list›)\r'],
                    ['eval_function("name", value)', '‹var›=eval_function("‹name›",‹value›)\r'],
                    '-',
                    ['get_platform()', 'get_platform()'],
                    ['clear_history()', 'clear_history()\r'],
                    ['get_time_ms()', 'get_time_ms()']
                ]
            ],
            [
                'TI Draw',
                [
                    ['from ti_draw import *', 'from ti_draw import *\r\n'],
                    '-',
                    [
                        'Shape',
                        [
                            ['draw_line()', 'draw_line(‹x1›,‹y1›,‹x2›,‹y2›)\r'],
                            ['draw_rect()', 'draw_rect(‹x›,‹y›,‹width›,‹height›)\r'],
                            ['fill_rect()', 'fill_rect(‹x›,‹y›,‹width›,‹height›)\r'],
                            ['draw_circle()', 'draw_circle(‹x›,‹y›,‹radius›)\r'],
                            ['fill_circle()', 'fill_circle(‹x›,‹y›,‹radius›)\r'],
                            ['draw_text()', 'draw_text(‹x›,‹y›,‹exprOrString›)\r'],
                            ['draw_arc()', 'draw_arc(‹x›,‹y›,‹width›,‹height›,‹startAngle›,‹arcAngle›)\r'],
                            ['fill_arc()', 'fill_arc(‹x›,‹y›,‹width›,‹height›,‹startAngle›,‹arcAngle›)\r'],
                            ['draw_poly()', 'draw_poly(‹x-list›,‹y-list›)\r'],
                            ['fill_poly()', 'fill_poly(‹x-list›,‹y-list›)\r'],
                            ['plot_xy()', 'plot_xy(‹x›,‹y›,‹shape›)\r']
                        ]
                    ],
                    [
                        'Control',
                        [
                            ['clear()', 'clear()\r'],
                            ['clear_rect()', 'clear_rect(‹x›,‹y›,‹width›,‹height›)\r'],
                            ['set_color()', 'set_color(‹red›,‹green›,‹blue›)\r'],
                            ['set_pen()', 'set_pen("‹thickness›","‹style›")\r'],
                            ['set_window()', 'set_window(‹xmin›,‹xmax›,‹ymin›,‹ymax›)\r'],
                            ['get_screen_dim()', 'get_screen_dim()'],
                            ['use_buffer()', 'use_buffer()\r'],
                            ['paint_buffer()', 'paint_buffer()\r']
                        ]
                    ]
                ]
            ],
            [
                'TI Image',
                [
                    ['from ti_image import *', 'from ti_image import *\r\n'],
                    '-',
                    [
                        'new_image(width, height, (r, g, b))',
                        '‹var›=new_image(‹width›,‹height›,(‹red›,‹green›,‹blue›))\r'
                    ],
                    ['copy_image(image)', '‹var›=copy_image(‹var›)\r']
                ]
            ]
        ]
    ]
];
