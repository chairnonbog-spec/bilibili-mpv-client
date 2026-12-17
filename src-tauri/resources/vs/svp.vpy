# SVPflow 运动估计插帧参考脚本（需先安装 VapourSynth + svpflow1.dll / svpflow2.dll）
# mpv 通过 vf=vapoursynth 加载本脚本。目标帧率可按需修改 60/120。
import vapoursynth as vs

core = vs.core
TARGET_FPS = 60
# 算法参数：pel 越高质量越好但更慢；gpu:1 启用 GPU 加速
super_params = "{pel:2,gpu:1,full:false,full_range:1}"
analyse_params = "{block:{w:32,h:32},main:{search:{type:4,distance:-12,bad:{range:-12,penalty:-14}}}}"
smoothfps_params = "{rate:{num:%d,den:1},algo:2,gpuid:0}" % TARGET_FPS

def svp_interp(clip):
    if clip.format.id != vs.YUV420P8:
        clip = core.resize.Bicubic(clip, format=vs.YUV420P8)
    super = core.svp1.Super(clip, super_params)
    vectors = core.svp1.Analyse(super["clip"], super["data"], analyse_params)
    out = core.svp2.SVPflow(
        super["clip"], super["data"], vectors["clip"], vectors["data"],
        smoothfps_params, src=clip,
    )
    return core.resize.Bicubic(out, format=clip.format.id)

# mpv vapoursynth 滤镜会读取最终 clip 变量
clip = svp_interp(clip)
