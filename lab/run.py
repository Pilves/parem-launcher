from lab import *


def setup():
    check('android', None, sh('getprop ro.build.version.release') + ' / ' + sh('getprop ro.product.cpu.abilist'))
    install(); launch(); shot('setup', dump=True)
    tap('Not now'); shot('optional'); tap('Done'); shot('home', dump=True)
    check('set home', None, set_home()); key('HOME'); time.sleep(1); shot('home-default')
    check('Parem in front', PKG in top(), top())


def drawer():
    swipe(0.5, 0.8, 0.5, 0.3); time.sleep(1); shot('drawer', dump=True)
    type_text('2+2'); shot('calc'); check('sum', bool(find('= 4')), texts(pkg=PKG)[:12])
    key('BACK'); key('BACK'); key('HOME')


def settings():
    home_menu(); shot('home-menu', dump=True)
    tap('Settings'); shot('settings', dump=True)
    check('prefs readable', bool(prefs()), list(prefs()))


main({'drawer': [setup, drawer], 'settings': [finish_setup, settings]})
